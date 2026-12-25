use crate::error::Result;
use crate::models::{StashApplyOptions, StashEntry, StashResult, StashSaveOptions};

// ==================== Stash Commands ====================

axis_command! {
    /// List all stash entries
    pub async fn stash_list(state) -> Result<Vec<StashEntry>> {
        state.get_git_service()?.read().await.stash_list().await
    }
}

axis_command! {
    /// Create a new stash
    pub async fn stash_save(
        state,
        options: StashSaveOptions,
    ) -> Result<StashResult> {
        state
            .get_git_service()?
            .write()
            .await
            .stash_save(&options)
            .await
    }
}

axis_command! {
    /// Apply a stash (keep it in the stash list)
    pub async fn stash_apply(
        state,
        options: StashApplyOptions,
    ) -> Result<StashResult> {
        state
            .get_git_service()?
            .write()
            .await
            .stash_apply(&options)
            .await
    }
}

axis_command! {
    /// Pop a stash (apply and remove from stash list)
    pub async fn stash_pop(
        state,
        options: StashApplyOptions,
    ) -> Result<StashResult> {
        state
            .get_git_service()?
            .write()
            .await
            .stash_pop(&options)
            .await
    }
}

axis_command! {
    /// Drop a stash entry
    pub async fn stash_drop(
        state,
        index: Option<usize>,
    ) -> Result<StashResult> {
        state
            .get_git_service()?
            .write()
            .await
            .stash_drop(index)
            .await
    }
}

axis_command! {
    /// Clear all stashes
    pub async fn stash_clear(state) -> Result<StashResult> {
        state.get_git_service()?.write().await.stash_clear().await
    }
}

axis_command! {
    /// Show the diff of a stash
    pub async fn stash_show(
        state,
        index: Option<usize>,
        stat_only: bool,
    ) -> Result<String> {
        state
            .get_git_service()?
            .read()
            .await
            .stash_show(index, stat_only)
            .await
    }
}

axis_command! {
    /// Create a branch from a stash
    pub async fn stash_branch(
        state,
        branch_name: String,
        index: Option<usize>,
    ) -> Result<StashResult> {
        state
            .get_git_service()?
            .write()
            .await
            .stash_branch(&branch_name, index)
            .await
    }
}
