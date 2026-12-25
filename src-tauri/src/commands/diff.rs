use crate::error::Result;
use crate::models::{DiffOptions, DiffTarget, FileDiff};
use crate::state::AppState;
#[cfg(feature = "app")]
use tauri::ipc::Response;
#[cfg(feature = "app")]
use tauri::State;

axis_command! {
    /// Get diff based on the specified target
    pub async fn get_diff(
        state,
        target: DiffTarget,
        options: Option<DiffOptions>,
    ) -> Result<Vec<FileDiff>> {
        let opts = options.unwrap_or_default();
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;
        let result = match target {
            DiffTarget::WorkdirToIndex => guard.diff_workdir(&opts).await,
            DiffTarget::IndexToHead => guard.diff_staged(&opts).await,
            DiffTarget::WorkdirToHead => guard.diff_head(&opts).await,
            DiffTarget::Commit { oid } => guard.diff_commit(&oid, &opts).await,
            DiffTarget::CommitToCommit { from, to } => guard.diff_commits(&from, &to, &opts).await,
        };
        drop(guard);
        result
    }
}

axis_command! {
    /// Get diff for a single file
    pub async fn get_file_diff(
        state,
        path: String,
        staged: bool,
        options: Option<DiffOptions>,
    ) -> Result<Option<FileDiff>> {
        state
            .get_git_service()?
            .read()
            .await
            .diff_file(&path, staged, &options.unwrap_or_default())
            .await
    }
}

/// Get file content at a specific commit (or working tree if no commit specified)
#[cfg(feature = "app")]
#[tauri::command]
pub async fn get_file_blob(
    state: State<'_, AppState>,
    path: String,
    commit_oid: Option<String>,
) -> Result<Response> {
    let data = file_blob(&state, &path, commit_oid.as_deref()).await?;
    Ok(Response::new(data))
}

/// The raw bytes behind `get_file_blob`, which the agent sends as a binary frame.
pub async fn file_blob(state: &AppState, path: &str, commit_oid: Option<&str>) -> Result<Vec<u8>> {
    state
        .get_git_service()?
        .read()
        .await
        .get_file_blob(path, commit_oid)
        .await
}
