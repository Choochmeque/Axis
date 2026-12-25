use crate::error::Result;
use crate::models::{GrepOptions, GrepResult};

// ==================== Search Commands ====================

axis_command! {
    /// Search for content in the repository working tree
    pub async fn grep_content(
        state,
        options: GrepOptions,
    ) -> Result<GrepResult> {
        state.get_git_service()?.read().await.grep(&options).await
    }
}

axis_command! {
    /// Search for content in a specific commit
    pub async fn grep_commit(
        state,
        commit_oid: String,
        options: GrepOptions,
    ) -> Result<GrepResult> {
        state
            .get_git_service()?
            .read()
            .await
            .grep_commit(&commit_oid, &options)
            .await
    }
}
