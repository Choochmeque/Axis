use crate::error::Result;
use crate::models::{AddWorktreeOptions, RemoveWorktreeOptions, Worktree, WorktreeResult};

// ==================== Worktree Commands ====================

axis_command! {
    /// List all worktrees
    pub async fn worktree_list(state) -> Result<Vec<Worktree>> {
        state.get_git_service()?.read().await.worktree_list().await
    }
}

axis_command! {
    /// Add a new worktree
    pub async fn worktree_add(
        state,
        options: AddWorktreeOptions,
    ) -> Result<WorktreeResult> {
        state
            .get_git_service()?
            .write()
            .await
            .worktree_add(&options)
            .await
    }
}

axis_command! {
    /// Remove a worktree
    pub async fn worktree_remove(
        state,
        options: RemoveWorktreeOptions,
    ) -> Result<WorktreeResult> {
        state
            .get_git_service()?
            .write()
            .await
            .worktree_remove(&options)
            .await
    }
}

axis_command! {
    /// Lock a worktree
    pub async fn worktree_lock(
        state,
        path: String,
        reason: Option<String>,
    ) -> Result<WorktreeResult> {
        state
            .get_git_service()?
            .write()
            .await
            .worktree_lock(&path, reason.as_deref())
            .await
    }
}

axis_command! {
    /// Unlock a worktree
    pub async fn worktree_unlock(
        state,
        path: String,
    ) -> Result<WorktreeResult> {
        state
            .get_git_service()?
            .write()
            .await
            .worktree_unlock(&path)
            .await
    }
}

axis_command! {
    /// Prune stale worktree references
    pub async fn worktree_prune(
        state,
        dry_run: bool,
    ) -> Result<WorktreeResult> {
        state
            .get_git_service()?
            .write()
            .await
            .worktree_prune(dry_run)
            .await
    }
}
