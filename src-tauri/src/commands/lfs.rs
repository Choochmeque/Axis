use crate::error::Result;
use crate::models::{
    GitEnvironment, LfsEnvironment, LfsFetchOptions, LfsFile, LfsMigrateOptions, LfsPruneOptions,
    LfsPruneResult, LfsPullOptions, LfsPushOptions, LfsResult, LfsStatus, LfsTrackedPattern,
};
use crate::services::ops::RepoOperations;

// ==================== LFS Commands ====================

axis_command! {
    /// Check if Git LFS is installed on the system
    pub async fn lfs_check_installed(_state) -> Result<(bool, Option<String>)> {
        RepoOperations::lfs_check_installed().await
    }
}

axis_command! {
    /// Get Git environment information (versions, paths, LFS availability)
    pub async fn get_git_environment(_state) -> Result<GitEnvironment> {
        RepoOperations::get_git_environment().await
    }
}

axis_command! {
    /// Get comprehensive LFS status for the current repository
    pub async fn lfs_status(state) -> Result<LfsStatus> {
        state.get_git_service()?.read().await.lfs_status().await
    }
}

axis_command! {
    /// Initialize LFS in the current repository
    pub async fn lfs_install(state) -> Result<LfsResult> {
        state.get_git_service()?.write().await.lfs_install().await
    }
}

axis_command! {
    /// Track a file pattern with LFS
    pub async fn lfs_track(state, pattern: String) -> Result<LfsResult> {
        state
            .get_git_service()?
            .write()
            .await
            .lfs_track(&pattern)
            .await
    }
}

axis_command! {
    /// Untrack a file pattern from LFS
    pub async fn lfs_untrack(state, pattern: String) -> Result<LfsResult> {
        state
            .get_git_service()?
            .write()
            .await
            .lfs_untrack(&pattern)
            .await
    }
}

axis_command! {
    /// List all tracked LFS patterns
    pub async fn lfs_list_patterns(state) -> Result<Vec<LfsTrackedPattern>> {
        state
            .get_git_service()?
            .read()
            .await
            .lfs_list_tracked_patterns()
            .await
    }
}

axis_command! {
    /// List all LFS files in the repository
    pub async fn lfs_list_files(state) -> Result<Vec<LfsFile>> {
        state.get_git_service()?.read().await.lfs_list_files().await
    }
}

axis_command! {
    /// Fetch LFS objects from remote
    pub async fn lfs_fetch(state, options: LfsFetchOptions) -> Result<LfsResult> {
        let remote = options.remote.as_deref().unwrap_or("origin");
        let ssh_creds = state.resolve_ssh_credentials(remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .lfs_fetch(&options, ssh_creds)
            .await
    }
}

axis_command! {
    /// Pull LFS objects (fetch + checkout)
    pub async fn lfs_pull(state, options: LfsPullOptions) -> Result<LfsResult> {
        let remote = options.remote.as_deref().unwrap_or("origin");
        let ssh_creds = state.resolve_ssh_credentials(remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .lfs_pull(&options, ssh_creds)
            .await
    }
}

axis_command! {
    /// Push LFS objects to remote
    pub async fn lfs_push(state, options: LfsPushOptions) -> Result<LfsResult> {
        let remote = options.remote.as_deref().unwrap_or("origin");
        let ssh_creds = state.resolve_ssh_credentials(remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .lfs_push(&options, ssh_creds)
            .await
    }
}

axis_command! {
    /// Migrate files to/from LFS
    pub async fn lfs_migrate(
        state,
        options: LfsMigrateOptions,
    ) -> Result<LfsResult> {
        state
            .get_git_service()?
            .write()
            .await
            .lfs_migrate(&options)
            .await
    }
}

axis_command! {
    /// Get LFS environment information
    pub async fn lfs_env(state) -> Result<LfsEnvironment> {
        state.get_git_service()?.read().await.lfs_env().await
    }
}

axis_command! {
    /// Check if a file is an LFS pointer
    pub async fn lfs_is_pointer(state, path: String) -> Result<bool> {
        state
            .get_git_service()?
            .read()
            .await
            .lfs_is_pointer(&path)
            .await
    }
}

axis_command! {
    /// Prune old LFS objects
    pub async fn lfs_prune(
        state,
        options: LfsPruneOptions,
    ) -> Result<LfsPruneResult> {
        state
            .get_git_service()?
            .write()
            .await
            .lfs_prune(&options)
            .await
    }
}
