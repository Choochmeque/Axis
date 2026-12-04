//! Pauses file watching and background fetch while no app is in the foreground.
//!
//! The agent holds no wake lock; idle work while the app is backgrounded only drains the battery.

use crate::events::{HeadChangedEvent, RefChangedEvent, RepositoryDirtyEvent};
use crate::host::{self, Host};
use crate::models::AppSettings;
use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Counts the connected apps that are in the foreground.
pub struct Lifecycle {
    state: Arc<AppState>,
    foreground: Mutex<usize>,
}

impl Lifecycle {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            foreground: Mutex::new(0),
        }
    }

    /// One app entered (`true`) or left (`false`) the foreground.
    pub async fn set(&self, foreground: bool) {
        let mut count = self.foreground.lock().await;
        let was = *count;
        *count = if foreground {
            was + 1
        } else {
            was.saturating_sub(1)
        };
        match (was, *count) {
            (0, 1) => self.resume().await,
            (1, 0) => self.pause(),
            _ => {}
        }
    }

    fn pause(&self) {
        log::info!("No app in the foreground, pausing file watching and background fetch");
        self.state.stop_background_fetch();
        self.state.repository_cache().set_watching(false);
    }

    async fn resume(&self) {
        log::info!("An app is in the foreground, resuming file watching and background fetch");
        let cache = self.state.repository_cache();
        cache.set_watching(true);

        let interval = match self.state.get_settings().await {
            Ok(settings) => settings.auto_fetch_interval,
            Err(e) => {
                log::error!("Failed to read settings, using the default fetch interval: {e}");
                AppSettings::default().auto_fetch_interval
            }
        };
        if let Err(e) = self.state.start_background_fetch(interval) {
            log::error!("Failed to start background fetch: {e}");
        }

        // Changes made while paused went unwatched.
        let paths = cache.list_paths();
        let commit_cache = self.state.commit_cache();
        for path in &paths {
            commit_cache.invalidate_repo(path);
        }
        match self.state.host() {
            Ok(host) => ask_to_reload(
                host.as_ref(),
                &paths,
                self.state.get_current_repository_path().as_deref(),
            ),
            Err(e) => log::error!("Cannot ask the app to reload: {e}"),
        }
    }
}

/// The events the file watcher would have sent for a change to every open repository.
fn ask_to_reload(host: &dyn Host, paths: &[PathBuf], active: Option<&Path>) {
    for path in paths {
        if Some(path.as_path()) == active {
            host::emit(host, &HeadChangedEvent);
            for ref_name in ["refs/tags/", "refs/stash"] {
                host::emit(
                    host,
                    &RefChangedEvent {
                        ref_name: ref_name.to_string(),
                    },
                );
            }
        } else {
            host::emit(
                host,
                &RepositoryDirtyEvent {
                    path: path.to_string_lossy().to_string(),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::RecordingHost;
    use crate::models::GraphOptions;
    use crate::services::{CommitCache, CommitCacheEntry};
    use crate::storage::Database;
    use std::sync::atomic::AtomicBool;
    use tempfile::TempDir;

    fn temp_repo() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("should create temp dir");
        git2::Repository::init(dir.path()).expect("should init repo");
        let path = dir
            .path()
            .canonicalize()
            .expect("should canonicalize repo path");
        (dir, path)
    }

    async fn new_state() -> Arc<AppState> {
        let db = Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        Arc::new(AppState::new(db))
    }

    fn count(host: &RecordingHost, name: &str) -> usize {
        host.names().iter().filter(|n| *n == name).count()
    }

    #[tokio::test]
    async fn work_runs_while_any_app_is_in_the_foreground() {
        let (_active_dir, active) = temp_repo();
        let (_other_dir, other) = temp_repo();
        let state = new_state().await;
        let host = RecordingHost::new();
        let data_dir = tempfile::tempdir().expect("should create temp dir");
        state.attach_host(host.clone(), data_dir.path().to_path_buf());
        state
            .switch_active_repository(&active)
            .await
            .expect("should open active repo");
        let other_handle = state
            .repository_cache()
            .get_or_open(
                &other,
                &state.watch_context().expect("host attached"),
                false,
            )
            .expect("should open other repo");
        let key = CommitCache::build_key(&active, &GraphOptions::default());
        state.commit_cache().set(
            key.clone(),
            CommitCacheEntry {
                commits: Vec::new(),
                max_lane: 0,
                has_more: false,
                is_prefetching: AtomicBool::new(false),
            },
        );
        let lifecycle = Lifecycle::new(Arc::clone(&state));

        // The first app in the foreground resumes work and asks it to reload.
        lifecycle.set(true).await;
        assert!(state.is_background_fetch_running());
        assert!(state.commit_cache().get(&key).is_none());
        assert_eq!(count(&host, "head-changed-event"), 1);
        assert_eq!(count(&host, "ref-changed-event"), 2);
        // The other repo's own watcher may report it dirty too.
        let dirty: Vec<_> = host
            .events
            .lock()
            .iter()
            .filter(|(name, _)| name == "repository-dirty-event")
            .map(|(_, payload)| payload.clone())
            .collect();
        let other_path = other.to_string_lossy();
        assert!(
            !dirty.is_empty() && dirty.iter().all(|p| p["path"] == *other_path),
            "{dirty:?}"
        );

        // A second app changes nothing until the last one leaves.
        lifecycle.set(true).await;
        lifecycle.set(false).await;
        assert!(state.is_background_fetch_running());
        assert!(other_handle.is_watching());
        assert_eq!(count(&host, "head-changed-event"), 1);

        lifecycle.set(false).await;
        assert!(!state.is_background_fetch_running());
        assert!(!other_handle.is_watching());

        // An unmatched leave is ignored; the next arrival resumes again.
        lifecycle.set(false).await;
        lifecycle.set(true).await;
        assert!(state.is_background_fetch_running());
        assert!(other_handle.is_watching());
        assert_eq!(count(&host, "head-changed-event"), 2);
        lifecycle.set(false).await;
    }

    #[test]
    fn ask_to_reload_refreshes_the_active_repo_and_marks_others_dirty() {
        let host = RecordingHost::new();
        let active = PathBuf::from("/repos/active");
        let other = PathBuf::from("/repos/other");
        ask_to_reload(
            host.as_ref(),
            &[active.clone(), other.clone()],
            Some(&active),
        );
        assert_eq!(
            *host.events.lock(),
            [
                ("head-changed-event".to_string(), serde_json::Value::Null),
                (
                    "ref-changed-event".to_string(),
                    serde_json::json!({ "refName": "refs/tags/" })
                ),
                (
                    "ref-changed-event".to_string(),
                    serde_json::json!({ "refName": "refs/stash" })
                ),
                (
                    "repository-dirty-event".to_string(),
                    serde_json::json!({ "path": other.to_string_lossy() })
                ),
            ]
        );
    }

    #[tokio::test]
    async fn resume_without_a_host_logs_and_continues() {
        let state = new_state().await;
        let lifecycle = Lifecycle::new(Arc::clone(&state));
        lifecycle.set(true).await;
        assert!(!state.is_background_fetch_running());
        lifecycle.set(false).await;
    }
}
