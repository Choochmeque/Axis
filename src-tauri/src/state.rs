use crate::error::{AxisError, Result};
use crate::host::HostHandle;
use crate::models::{AppSettings, ListRemoteOptions, Repository, SshCredentials};
use crate::services::ops::RepoOperations;
use crate::services::{
    AvatarService, BackgroundFetchService, CommitCache, FetchContext, GitService,
    IntegrationService, ProgressRegistry, SignatureVerificationCache, SshKeyService, WatchContext,
};
use crate::storage::Database;
use crate::storage::RecentRepositoryRow;
use parking_lot::{Mutex, RwLock};
use secrecy::SecretString;
use std::collections::HashMap;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Wrapper that holds an `Arc<GitService>` and a shared `RwLock` for read/write coordination.
///
/// Read operations acquire a shared lock (concurrent readers allowed).
/// Write operations acquire an exclusive lock (blocks all other access).
/// The `RwLock` coordinates across both `git2` and git CLI operations.
#[derive(Clone)]
pub struct GitServiceHandle {
    service: Arc<GitService>,
    rw_lock: Arc<tokio::sync::RwLock<()>>,
}

/// Guard for shared read access to a repository.
/// Multiple readers can hold this simultaneously.
/// Derefs to `RepoOperations` for unified async domain methods.
pub struct RepoReadGuard<'a> {
    _guard: tokio::sync::RwLockReadGuard<'a, ()>,
    ops: RepoOperations,
}

/// Guard for exclusive write access to a repository.
/// Only one writer at a time; blocks all readers.
/// Derefs to `RepoOperations` for unified async domain methods.
pub struct RepoWriteGuard<'a> {
    _guard: tokio::sync::RwLockWriteGuard<'a, ()>,
    ops: RepoOperations,
}

impl Deref for RepoReadGuard<'_> {
    type Target = RepoOperations;
    fn deref(&self) -> &RepoOperations {
        &self.ops
    }
}

impl Deref for RepoWriteGuard<'_> {
    type Target = RepoOperations;
    fn deref(&self) -> &RepoOperations {
        &self.ops
    }
}

impl GitServiceHandle {
    pub fn new(service: GitService) -> Self {
        Self {
            service: Arc::new(service),
            rw_lock: Arc::new(tokio::sync::RwLock::new(())),
        }
    }

    /// Acquire shared read access (concurrent readers allowed)
    pub async fn read(&self) -> RepoReadGuard<'_> {
        let guard = self.rw_lock.read().await;
        RepoReadGuard {
            _guard: guard,
            ops: RepoOperations::new(self.service.clone()),
        }
    }

    /// Acquire exclusive write access (blocks all other access)
    pub async fn write(&self) -> RepoWriteGuard<'_> {
        let guard = self.rw_lock.write().await;
        RepoWriteGuard {
            _guard: guard,
            ops: RepoOperations::new(self.service.clone()),
        }
    }

    /// Set active state (lock-free, delegates to `FileWatcher`'s `AtomicBool`)
    pub fn set_active(&self, active: bool) {
        self.service.set_active(active);
    }

    /// Pause or resume this repository's file watcher
    pub fn set_watching(&self, watching: bool) -> Result<()> {
        self.service.set_watching(watching)
    }

    #[cfg(test)]
    pub fn is_watching(&self) -> bool {
        self.service.is_watching()
    }
}

/// Cache for open repository services.
/// Stores `GitService` instances keyed by repository path.
pub struct RepositoryCache {
    repos: RwLock<HashMap<PathBuf, GitServiceHandle>>,
    /// False while file watching is paused. Held through a pause/resume so a repo
    /// opened meanwhile ends in the same state as the rest.
    watching: Mutex<bool>,
}

impl RepositoryCache {
    pub fn new() -> Self {
        Self {
            repos: RwLock::new(HashMap::new()),
            watching: Mutex::new(true),
        }
    }

    /// Get an existing cached service handle (without opening if not cached)
    pub fn get(&self, path: &Path) -> Option<GitServiceHandle> {
        let repos = self.repos.read();
        repos.get(path).cloned()
    }

    /// Get or open a repository service
    pub fn get_or_open(
        &self,
        path: &Path,
        ctx: &WatchContext,
        is_active: bool,
    ) -> Result<GitServiceHandle> {
        // Check if already cached
        {
            let repos = self.repos.read();
            if let Some(handle) = repos.get(path) {
                return Ok(handle.clone());
            }
        }

        // Open and cache
        let service = GitService::open(path, ctx.clone(), is_active)?;
        let handle = GitServiceHandle::new(service);

        self.repos
            .write()
            .insert(path.to_path_buf(), handle.clone());

        // After the insert: a concurrent `set_watching` either sees this repo or finishes before we read the flag.
        let watching = self.watching.lock();
        if !*watching {
            handle.set_watching(false)?;
        }
        drop(watching);

        Ok(handle)
    }

    /// Pause or resume file watching for every cached repository
    #[cfg(any(test, feature = "agent"))]
    pub fn set_watching(&self, watching: bool) {
        let mut flag = self.watching.lock();
        *flag = watching;
        let repos: Vec<_> = self
            .repos
            .read()
            .iter()
            .map(|(path, handle)| (path.clone(), handle.clone()))
            .collect();
        for (path, handle) in repos {
            if let Err(e) = handle.set_watching(watching) {
                log::error!("Failed to resume file watching for {}: {e}", path.display());
            }
        }
        // Held until every watcher is switched, see `get_or_open`.
        drop(flag);
    }

    /// Set the active repository, updating all cached services
    pub fn set_active(&self, active_path: &Path) {
        let repos = self.repos.read();
        for (path, handle) in repos.iter() {
            handle.set_active(path == active_path);
        }
    }

    /// Remove a repository from the cache
    pub fn remove(&self, path: &Path) {
        self.repos.write().remove(path);
    }

    /// List all cached repository paths
    pub fn list_paths(&self) -> Vec<PathBuf> {
        self.repos.read().keys().cloned().collect()
    }

    #[cfg(test)]
    /// Check if a repository is cached
    pub fn contains(&self, path: &Path) -> bool {
        self.repos.read().contains_key(path)
    }

    #[cfg(test)]
    /// Get the number of cached repositories
    pub fn len(&self) -> usize {
        self.repos.read().len()
    }

    #[cfg(test)]
    /// Check if cache is empty
    pub fn is_empty(&self) -> bool {
        self.repos.read().is_empty()
    }
}

impl Default for RepositoryCache {
    fn default() -> Self {
        Self::new()
    }
}

/// In-memory cache for SSH key passphrases (`SecretString` zeroes memory on drop)
#[derive(Default)]
pub struct SshPassphraseCache {
    entries: RwLock<HashMap<String, SecretString>>,
}

impl SshPassphraseCache {
    /// Get a cached passphrase (returns clone)
    pub fn get(&self, key_path: &str) -> Option<SecretString> {
        self.entries.read().get(key_path).cloned()
    }

    pub fn set(&self, key_path: String, passphrase: SecretString) {
        self.entries.write().insert(key_path, passphrase);
    }

    pub fn remove(&self, key_path: &str) {
        self.entries.write().remove(key_path);
    }

    #[cfg(test)]
    pub fn clear(&self) {
        self.entries.write().clear();
    }
}

pub struct AppState {
    active_repository_path: RwLock<Option<PathBuf>>,
    repository_cache: Arc<RepositoryCache>,
    commit_cache: Arc<CommitCache>,
    signature_verification_cache: Arc<SignatureVerificationCache>,
    database: Arc<Database>,
    host: RwLock<Option<HostHandle>>,
    app_data_dir: RwLock<Option<PathBuf>>,
    background_fetch: BackgroundFetchService,
    avatar_service: RwLock<Option<Arc<AvatarService>>>,
    integration_service: RwLock<Option<Arc<IntegrationService>>>,
    progress_registry: Arc<ProgressRegistry>,
    ssh_passphrase_cache: Arc<SshPassphraseCache>,
    /// Pending update ready to download & install
    #[cfg(desktop)]
    pending_update: Mutex<Option<tauri_plugin_updater::Update>>,
}

impl AppState {
    pub fn new(database: Database) -> Self {
        let database = Arc::new(database);
        let integration_service = IntegrationService::new(Arc::clone(&database));

        Self {
            active_repository_path: RwLock::new(None),
            repository_cache: Arc::new(RepositoryCache::new()),
            commit_cache: Arc::new(CommitCache::new()),
            signature_verification_cache: Arc::new(SignatureVerificationCache::new()),
            database,
            host: RwLock::new(None),
            app_data_dir: RwLock::new(None),
            background_fetch: BackgroundFetchService::new(),
            avatar_service: RwLock::new(None),
            integration_service: RwLock::new(Some(Arc::new(integration_service))),
            progress_registry: Arc::new(ProgressRegistry::new()),
            ssh_passphrase_cache: Arc::new(SshPassphraseCache::default()),
            #[cfg(desktop)]
            pending_update: Mutex::new(None),
        }
    }

    /// Attach the host and app data directory (must be called during setup)
    pub fn attach_host(&self, host: HostHandle, app_data_dir: PathBuf) {
        let avatar_service = AvatarService::new(&app_data_dir);
        *self.avatar_service.write() = Some(Arc::new(avatar_service));
        *self.host.write() = Some(host);
        *self.app_data_dir.write() = Some(app_data_dir);
    }

    /// Get the host for emitting events and opening URLs
    pub fn host(&self) -> Result<HostHandle> {
        self.host
            .read()
            .clone()
            .ok_or_else(|| AxisError::Other("Host not attached".to_string()))
    }

    /// Get the app data directory
    pub fn app_data_dir(&self) -> Result<PathBuf> {
        self.app_data_dir
            .read()
            .clone()
            .ok_or_else(|| AxisError::Other("Host not attached".to_string()))
    }

    /// Context for creating repository file watchers
    pub fn watch_context(&self) -> Result<WatchContext> {
        Ok(WatchContext {
            host: self.host()?,
            commit_cache: self.commit_cache(),
        })
    }

    fn fetch_context(&self) -> Result<FetchContext> {
        Ok(FetchContext {
            cache: self.repository_cache(),
            database: Arc::clone(&self.database),
            passphrases: Arc::clone(&self.ssh_passphrase_cache),
            host: self.host()?,
        })
    }

    /// Get the repository cache (for background fetch service)
    pub fn repository_cache(&self) -> Arc<RepositoryCache> {
        Arc::clone(&self.repository_cache)
    }

    /// Get the commit cache for graph data
    pub fn commit_cache(&self) -> Arc<CommitCache> {
        Arc::clone(&self.commit_cache)
    }

    /// Get the signature verification cache
    pub fn signature_verification_cache(&self) -> Arc<SignatureVerificationCache> {
        Arc::clone(&self.signature_verification_cache)
    }

    /// Get the avatar service
    pub fn avatar_service(&self) -> Result<Arc<AvatarService>> {
        self.avatar_service
            .read()
            .clone()
            .ok_or_else(|| AxisError::Other("Avatar service not initialized".to_string()))
    }

    /// Get the integration service
    pub fn integration_service(&self) -> Result<Arc<IntegrationService>> {
        self.integration_service
            .read()
            .clone()
            .ok_or_else(|| AxisError::Other("Integration service not initialized".to_string()))
    }

    /// Get the progress registry for operation cancellation
    pub fn progress_registry(&self) -> Arc<ProgressRegistry> {
        self.progress_registry.clone()
    }

    /// Set/switch the active repository (adds to cache if needed)
    pub async fn switch_active_repository(&self, path: &Path) -> Result<Repository> {
        let ctx = self.watch_context()?;

        // Ensure the repo is cached
        let handle = self.repository_cache.get_or_open(path, &ctx, true)?;

        // Update active flags
        self.repository_cache.set_active(path);

        *self.active_repository_path.write() = Some(path.to_path_buf());

        // Return repo info
        let result = handle.read().await.get_repository_info().await;
        result
    }

    pub fn get_current_repository_path(&self) -> Option<PathBuf> {
        self.active_repository_path.read().clone()
    }

    pub fn close_current_repository(&self) {
        let mut repo_path = self.active_repository_path.write();
        *repo_path = None;
    }

    /// Close a specific repository and remove from cache
    pub fn close_repository(&self, path: &Path) {
        self.repository_cache.remove(path);
        self.commit_cache.invalidate_repo(path);
        self.signature_verification_cache.invalidate_repo(path);

        // Clear active if this was it
        let mut active = self.active_repository_path.write();
        if active.as_ref().map(std::path::PathBuf::as_path) == Some(path) {
            *active = None;
        }
    }

    pub fn ensure_repository_open(&self) -> Result<PathBuf> {
        self.get_current_repository_path()
            .ok_or(AxisError::NoRepositoryOpen)
    }

    /// Get the `GitService` handle for the active repository
    pub fn get_git_service(&self) -> Result<GitServiceHandle> {
        let path = self.ensure_repository_open()?;
        let ctx = self.watch_context()?;
        self.repository_cache.get_or_open(&path, &ctx, true)
    }

    pub async fn add_recent_repository(&self, path: &Path, name: &str) -> Result<()> {
        self.database.add_recent_repository(path, name).await
    }

    pub async fn get_recent_repositories(&self) -> Result<Vec<RecentRepositoryRow>> {
        self.database.get_recent_repositories().await
    }

    pub async fn remove_recent_repository(&self, path: &Path) -> Result<()> {
        self.database.remove_recent_repository(path).await
    }

    pub async fn pin_repository(&self, path: &Path) -> Result<()> {
        self.database.pin_repository(path).await
    }

    pub async fn unpin_repository(&self, path: &Path) -> Result<()> {
        self.database.unpin_repository(path).await
    }

    pub async fn get_settings(&self) -> Result<AppSettings> {
        self.database.get_settings().await
    }

    pub async fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        self.database.save_settings(settings).await
    }

    pub async fn get_secret(&self, key: &str) -> Result<Option<String>> {
        self.database.get_secret(key).await
    }

    pub async fn set_secret(&self, key: &str, value: &str) -> Result<()> {
        self.database.set_secret(key, value).await
    }

    pub async fn has_secret(&self, key: &str) -> Result<bool> {
        self.database.has_secret(key).await
    }

    pub async fn delete_secret(&self, key: &str) -> Result<()> {
        self.database.delete_secret(key).await
    }

    /// Start the background fetch service
    pub fn start_background_fetch(&self, interval_minutes: u32) -> Result<()> {
        self.background_fetch
            .start(self.fetch_context()?, interval_minutes);
        Ok(())
    }

    #[cfg(any(test, feature = "agent"))]
    /// Stop the background fetch service
    pub fn stop_background_fetch(&self) {
        self.background_fetch.stop();
    }

    /// Restart the background fetch service with a new interval
    pub fn restart_background_fetch(&self, interval_minutes: u32) -> Result<()> {
        self.background_fetch
            .restart(self.fetch_context()?, interval_minutes);
        Ok(())
    }

    #[cfg(test)]
    /// Check if background fetch is running
    pub fn is_background_fetch_running(&self) -> bool {
        self.background_fetch.is_running()
    }

    /// Get a reference to the database
    pub fn database(&self) -> &Database {
        &self.database
    }

    /// Get the current repository path as a string
    pub fn get_repo_path_string(&self) -> Result<String> {
        let path = self.ensure_repository_open()?;
        Ok(path.to_string_lossy().to_string())
    }

    /// Resolve the SSH key for a remote operation
    pub async fn resolve_ssh_key_for_remote(&self, remote_name: &str) -> Result<Option<String>> {
        let settings = self.get_settings().await?;
        let repo_path = self.get_repo_path_string()?;
        Ok(SshKeyService::resolve_ssh_key(
            &self.database,
            &repo_path,
            remote_name,
            settings.default_ssh_key.as_ref(),
        )
        .await)
    }

    /// Resolve SSH credentials (key path + cached passphrase) for a remote
    pub async fn resolve_ssh_credentials(
        &self,
        remote_name: &str,
    ) -> Result<Option<SshCredentials>> {
        let ssh_key = self.resolve_ssh_key_for_remote(remote_name).await?;
        Ok(ssh_key.map(|key_path| {
            let passphrase = self.get_cached_ssh_passphrase(&key_path);
            SshCredentials {
                key_path,
                passphrase,
            }
        }))
    }

    // ==================== Pending Update ====================

    /// Store a pending update for later download & install
    #[cfg(desktop)]
    pub fn set_pending_update(&self, update: tauri_plugin_updater::Update) {
        *self.pending_update.lock() = Some(update);
    }

    /// Take the pending update (removes it from state)
    #[cfg(desktop)]
    pub fn take_pending_update(&self) -> Option<tauri_plugin_updater::Update> {
        self.pending_update.lock().take()
    }

    // ==================== SSH Passphrase Cache ====================

    /// Cache an SSH key passphrase in secure memory
    pub fn cache_ssh_passphrase(&self, key_path: &str, passphrase: String) {
        self.ssh_passphrase_cache
            .set(key_path.to_string(), SecretString::from(passphrase));
        log::debug!("Cached passphrase for SSH key: {key_path}");
    }

    /// Get a cached passphrase for an SSH key (returns clone)
    pub fn get_cached_ssh_passphrase(&self, key_path: &str) -> Option<SecretString> {
        self.ssh_passphrase_cache.get(key_path)
    }

    /// Clear a cached passphrase (`SecretString` zeroes memory on drop)
    pub fn clear_cached_ssh_passphrase(&self, key_path: &str) {
        self.ssh_passphrase_cache.remove(key_path);
        log::debug!("Cleared cached passphrase for SSH key: {key_path}");
    }

    #[cfg(test)]
    /// Clear all cached passphrases (all `SecretStrings` zeroed on drop)
    pub fn clear_all_ssh_passphrases(&self) {
        self.ssh_passphrase_cache.clear();
        log::debug!("Cleared all cached SSH passphrases");
    }

    /// Fetch a commit author's avatar URL from the integration provider.
    pub async fn get_integration_commit_avatar(&self, sha: &str) -> Option<String> {
        let remotes = self
            .get_git_service()
            .ok()?
            .read()
            .await
            .list_remotes(ListRemoteOptions::default())
            .await
            .ok()?;

        let remote_url = remotes
            .iter()
            .find(|r| r.name == "origin")
            .and_then(|r| r.url.clone())
            .or_else(|| remotes.first().and_then(|r| r.url.clone()))?;

        let detected = crate::services::detect_provider(&remote_url)?;

        let service = self.integration_service().ok()?;
        let provider = service.get_provider(detected.provider).await.ok()?;

        let commit = provider
            .get_commit(&detected.owner, &detected.repo, sha)
            .await
            .ok()?;

        commit.author_avatar_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RefChangedEvent;
    use crate::host::{self, RecordingHost};
    use std::path::PathBuf;

    // ==================== RepositoryCache Tests ====================

    #[test]
    fn test_repository_cache_new() {
        let cache = RepositoryCache::new();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn test_repository_cache_default() {
        let cache = RepositoryCache::default();
        assert!(cache.is_empty());
    }

    #[test]
    fn test_repository_cache_get_nonexistent() {
        let cache = RepositoryCache::new();
        let path = PathBuf::from("/nonexistent/repo");
        let result = cache.get(&path);
        assert!(result.is_none());
    }

    #[test]
    fn test_repository_cache_contains_empty() {
        let cache = RepositoryCache::new();
        let path = PathBuf::from("/some/path");
        assert!(!cache.contains(&path));
    }

    #[test]
    fn test_repository_cache_list_paths_empty() {
        let cache = RepositoryCache::new();
        let paths = cache.list_paths();
        assert_eq!(paths, [] as [std::path::PathBuf; 0]);
    }

    #[test]
    fn test_repository_cache_remove_nonexistent() {
        let cache = RepositoryCache::new();
        let path = PathBuf::from("/some/path");
        // Should not panic when removing non-existent path
        cache.remove(&path);
        assert!(cache.is_empty());
    }

    #[test]
    fn test_repository_cache_len_empty() {
        let cache = RepositoryCache::new();
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn test_repository_cache_is_empty_true() {
        let cache = RepositoryCache::new();
        assert!(cache.is_empty());
    }

    #[test]
    fn set_watching_pauses_cached_and_newly_opened_repos() {
        let first = tempfile::tempdir().expect("should create temp dir");
        let second = tempfile::tempdir().expect("should create temp dir");
        git2::Repository::init(first.path()).expect("should init repo");
        git2::Repository::init(second.path()).expect("should init repo");
        let ctx = WatchContext {
            host: RecordingHost::new(),
            commit_cache: Arc::new(CommitCache::new()),
        };
        let cache = RepositoryCache::new();

        let open = cache
            .get_or_open(first.path(), &ctx, true)
            .expect("should open repo");
        assert!(open.is_watching());

        cache.set_watching(false);
        assert!(!open.is_watching());
        let opened_while_paused = cache
            .get_or_open(second.path(), &ctx, false)
            .expect("should open repo");
        assert!(!opened_while_paused.is_watching());

        cache.set_watching(true);
        assert!(open.is_watching());
        assert!(opened_while_paused.is_watching());
    }

    // ==================== GitServiceHandle Tests ====================
    // Note: GitServiceHandle requires a real GitService which needs a repository,
    // so we use integration tests with temporary repos for those.

    // ==================== AppState Basic Tests ====================
    // Note: AppState requires Database and an attached Host, testing basic error paths

    #[tokio::test]
    async fn test_app_state_get_current_repository_path_none() {
        // Create a temporary in-memory database for testing
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Initially no repository should be active
        assert!(state.get_current_repository_path().is_none());
    }

    #[tokio::test]
    async fn test_app_state_ensure_repository_open_error() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let result = state.ensure_repository_open();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn host_before_attach_is_error() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        assert!(matches!(state.host(), Err(AxisError::Other(m)) if m == "Host not attached"));
        assert!(
            matches!(state.app_data_dir(), Err(AxisError::Other(m)) if m == "Host not attached")
        );

        *state.active_repository_path.write() = Some(PathBuf::from("/test/repo"));
        assert!(
            matches!(state.get_git_service(), Err(AxisError::Other(m)) if m == "Host not attached")
        );
    }

    #[tokio::test]
    async fn attach_host_sets_host_dir_and_avatar_service() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);
        let dir = tempfile::tempdir().expect("should create temp dir");
        let recorder = RecordingHost::new();

        state.attach_host(recorder.clone(), dir.path().to_path_buf());

        let attached = state.host().expect("host should be attached");
        host::emit(
            attached.as_ref(),
            &RefChangedEvent {
                ref_name: "refs/heads/main".into(),
            },
        );
        assert_eq!(recorder.names(), ["ref-changed-event"]);
        assert_eq!(
            state.app_data_dir().expect("app data dir should be set"),
            dir.path()
        );
        assert!(state.avatar_service().is_ok());
    }

    #[tokio::test]
    async fn test_app_state_close_current_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Close when nothing is open should not panic
        state.close_current_repository();
        assert!(state.get_current_repository_path().is_none());
    }

    #[tokio::test]
    async fn test_app_state_close_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let path = PathBuf::from("/test/repo");
        // Close non-existent repo should not panic
        state.close_repository(&path);
        assert!(state.get_current_repository_path().is_none());
    }

    #[tokio::test]
    async fn test_app_state_repository_cache() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let cache = state.repository_cache();
        assert!(cache.is_empty());
    }

    #[tokio::test]
    async fn test_app_state_commit_cache() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Just verify we can get the commit cache
        let _cache = state.commit_cache();
    }

    #[tokio::test]
    async fn test_app_state_signature_verification_cache() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let cache = state.signature_verification_cache();
        // Should be empty initially
        assert!(cache.get("anything").is_none());
    }

    #[tokio::test]
    async fn test_app_state_avatar_service_not_initialized() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Avatar service is not initialized until attach_host is called
        let result = state.avatar_service();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_app_state_integration_service() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Integration service is initialized in new()
        let result = state.integration_service();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_app_state_progress_registry() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let registry = state.progress_registry();
        // Verify registry works
        let token = registry.register("test-op");
        assert!(!token.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test]
    async fn test_app_state_background_fetch_not_running() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Initially not running
        assert!(!state.is_background_fetch_running());
    }

    #[tokio::test]
    async fn test_app_state_stop_background_fetch() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Stop should not panic even if not running
        state.stop_background_fetch();
        assert!(!state.is_background_fetch_running());
    }

    #[tokio::test]
    async fn test_app_state_get_settings() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let result = state.get_settings().await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_app_state_save_settings() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let settings = AppSettings::default();
        let result = state.save_settings(&settings).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_app_state_get_recent_repositories_empty() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let result = state.get_recent_repositories().await;
        assert!(result.is_ok());
        assert!(result.expect("should get repos").is_empty());
    }

    #[tokio::test]
    async fn test_app_state_add_recent_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let path = PathBuf::from("/test/repo");
        let result = state.add_recent_repository(&path, "test-repo").await;
        assert!(result.is_ok());

        let repos = state
            .get_recent_repositories()
            .await
            .expect("should get repos");
        assert_eq!(repos.len(), 1);
    }

    #[tokio::test]
    async fn test_app_state_remove_recent_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let path = PathBuf::from("/test/repo");
        state
            .add_recent_repository(&path, "test-repo")
            .await
            .expect("should add");

        let result = state.remove_recent_repository(&path).await;
        assert!(result.is_ok());

        let repos = state
            .get_recent_repositories()
            .await
            .expect("should get repos");
        assert!(repos.is_empty());
    }

    // ==================== Pin Repository Tests ====================

    #[tokio::test]
    async fn test_app_state_pin_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let path = PathBuf::from("/test/repo");
        state
            .add_recent_repository(&path, "test-repo")
            .await
            .expect("should add");
        state.pin_repository(&path).await.expect("should pin");

        let repos = state
            .get_recent_repositories()
            .await
            .expect("should get repos");
        assert_eq!(repos.len(), 1);
        assert!(repos[0].is_pinned);
    }

    #[tokio::test]
    async fn test_app_state_unpin_repository() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        let path = PathBuf::from("/test/repo");
        state
            .add_recent_repository(&path, "test-repo")
            .await
            .expect("should add");
        state.pin_repository(&path).await.expect("should pin");
        state.unpin_repository(&path).await.expect("should unpin");

        let repos = state
            .get_recent_repositories()
            .await
            .expect("should get repos");
        assert_eq!(repos.len(), 1);
        assert!(!repos[0].is_pinned);
    }

    #[tokio::test]
    async fn test_app_state_secrets() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Initially no secret
        assert!(!state.has_secret("test-key").await.expect("should check"));
        assert!(state
            .get_secret("test-key")
            .await
            .expect("should get")
            .is_none());

        // Set secret
        state
            .set_secret("test-key", "test-value")
            .await
            .expect("should set");
        assert!(state.has_secret("test-key").await.expect("should check"));
        assert_eq!(
            state.get_secret("test-key").await.expect("should get"),
            Some("test-value".to_string())
        );

        // Delete secret
        state
            .delete_secret("test-key")
            .await
            .expect("should delete");
        assert!(!state.has_secret("test-key").await.expect("should check"));
    }

    #[tokio::test]
    async fn test_app_state_get_git_service_error() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // No repository open
        let result = state.get_git_service();
        assert!(result.is_err());
    }

    // ==================== SSH Passphrase Cache Tests ====================

    #[tokio::test]
    async fn test_ssh_passphrase_cache_empty() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        assert!(state.get_cached_ssh_passphrase("~/.ssh/id_rsa").is_none());
    }

    #[tokio::test]
    async fn test_ssh_passphrase_cache_store_and_retrieve() {
        use secrecy::ExposeSecret;

        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        state.cache_ssh_passphrase("~/.ssh/id_rsa", "my_secret".to_string());

        let cached = state
            .get_cached_ssh_passphrase("~/.ssh/id_rsa")
            .expect("should have cached passphrase");
        assert_eq!(cached.expose_secret(), "my_secret");
    }

    #[tokio::test]
    async fn test_ssh_passphrase_cache_clear_single() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        state.cache_ssh_passphrase("~/.ssh/key1", "pass1".to_string());
        state.cache_ssh_passphrase("~/.ssh/key2", "pass2".to_string());

        state.clear_cached_ssh_passphrase("~/.ssh/key1");

        assert!(state.get_cached_ssh_passphrase("~/.ssh/key1").is_none());
        assert!(state.get_cached_ssh_passphrase("~/.ssh/key2").is_some());
    }

    #[tokio::test]
    async fn test_ssh_passphrase_cache_clear_all() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        state.cache_ssh_passphrase("~/.ssh/key1", "pass1".to_string());
        state.cache_ssh_passphrase("~/.ssh/key2", "pass2".to_string());

        state.clear_all_ssh_passphrases();

        assert!(state.get_cached_ssh_passphrase("~/.ssh/key1").is_none());
        assert!(state.get_cached_ssh_passphrase("~/.ssh/key2").is_none());
    }

    #[tokio::test]
    async fn test_ssh_passphrase_cache_overwrite() {
        use secrecy::ExposeSecret;

        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        state.cache_ssh_passphrase("~/.ssh/key", "old_pass".to_string());
        state.cache_ssh_passphrase("~/.ssh/key", "new_pass".to_string());

        let cached = state
            .get_cached_ssh_passphrase("~/.ssh/key")
            .expect("should have cached passphrase");
        assert_eq!(cached.expose_secret(), "new_pass");
    }

    #[tokio::test]
    async fn test_ssh_passphrase_cache_clear_nonexistent() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Should not panic
        state.clear_cached_ssh_passphrase("~/.ssh/nonexistent");
    }

    // ==================== Pending Update Tests ====================

    #[cfg(desktop)]
    #[tokio::test]
    async fn test_pending_update_initially_none() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        assert!(state.take_pending_update().is_none());
    }

    #[cfg(desktop)]
    #[tokio::test]
    async fn test_take_pending_update_returns_none_when_empty() {
        let db = crate::storage::Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);

        // Multiple takes should all return None
        assert!(state.take_pending_update().is_none());
        assert!(state.take_pending_update().is_none());
    }
}
