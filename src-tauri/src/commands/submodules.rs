use crate::error::Result;
use crate::models::{
    AddSubmoduleOptions, ListSubmoduleOptions, Submodule, SubmoduleResult, SyncSubmoduleOptions,
    UpdateSubmoduleOptions,
};

// ==================== Submodule Commands ====================

axis_command! {
    /// List all submodules
    pub async fn submodule_list(
        state,
        options: Option<ListSubmoduleOptions>,
    ) -> Result<Vec<Submodule>> {
        state
            .get_git_service()?
            .read()
            .await
            .submodule_list(&options.unwrap_or_default())
            .await
    }
}

axis_command! {
    /// Add a new submodule
    pub async fn submodule_add(
        state,
        options: AddSubmoduleOptions,
    ) -> Result<SubmoduleResult> {
        let ssh_creds = state.resolve_ssh_credentials("origin").await?;
        state
            .get_git_service()?
            .write()
            .await
            .submodule_add(&options, ssh_creds)
            .await
    }
}

axis_command! {
    /// Initialize submodules
    pub async fn submodule_init(
        state,
        paths: Vec<String>,
    ) -> Result<SubmoduleResult> {
        state
            .get_git_service()?
            .write()
            .await
            .submodule_init(&paths)
            .await
    }
}

axis_command! {
    /// Update submodules
    pub async fn submodule_update(
        state,
        options: UpdateSubmoduleOptions,
    ) -> Result<SubmoduleResult> {
        let ssh_creds = state.resolve_ssh_credentials("origin").await?;
        state
            .get_git_service()?
            .write()
            .await
            .submodule_update(&options, ssh_creds)
            .await
    }
}

axis_command! {
    /// Sync submodule URLs from .gitmodules
    pub async fn submodule_sync(
        state,
        options: SyncSubmoduleOptions,
    ) -> Result<SubmoduleResult> {
        state
            .get_git_service()?
            .write()
            .await
            .submodule_sync(&options)
            .await
    }
}

axis_command! {
    /// Deinitialize submodules
    pub async fn submodule_deinit(
        state,
        paths: Vec<String>,
        force: bool,
    ) -> Result<SubmoduleResult> {
        state
            .get_git_service()?
            .write()
            .await
            .submodule_deinit(&paths, force)
            .await
    }
}

axis_command! {
    /// Remove a submodule completely
    pub async fn submodule_remove(state, path: String) -> Result<SubmoduleResult> {
        state
            .get_git_service()?
            .write()
            .await
            .submodule_remove(&path)
            .await
    }
}

axis_command! {
    /// Get summary of submodule changes
    pub async fn submodule_summary(state) -> Result<String> {
        state
            .get_git_service()?
            .read()
            .await
            .submodule_summary()
            .await
    }
}
