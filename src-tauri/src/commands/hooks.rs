use crate::error::Result;
use crate::models::{GitHookType, HookDetails, HookInfo, HookTemplate};

axis_command! {
    /// List all hooks with their status
    pub async fn list_hooks(state) -> Result<Vec<HookInfo>> {
        Ok(state.get_git_service()?.read().await.list_hooks())
    }
}

axis_command! {
    /// Get hook details including content
    pub async fn get_hook(state, hook_type: GitHookType) -> Result<HookDetails> {
        state
            .get_git_service()?
            .read()
            .await
            .get_hook_details(hook_type)
    }
}

axis_command! {
    /// Create a new hook
    pub async fn create_hook(
        state,
        hook_type: GitHookType,
        content: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .create_hook(hook_type, &content)
    }
}

axis_command! {
    /// Update an existing hook
    pub async fn update_hook(
        state,
        hook_type: GitHookType,
        content: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .update_hook(hook_type, &content)
    }
}

axis_command! {
    /// Delete a hook
    pub async fn delete_hook(state, hook_type: GitHookType) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .delete_hook(hook_type)
    }
}

axis_command! {
    /// Toggle hook enabled/disabled state
    /// Returns the new enabled state
    pub async fn toggle_hook(state, hook_type: GitHookType) -> Result<bool> {
        state
            .get_git_service()?
            .write()
            .await
            .toggle_hook(hook_type)
    }
}

axis_command! {
    /// Get available hook templates
    pub async fn get_hook_templates(state) -> Result<Vec<HookTemplate>> {
        Ok(state.get_git_service()?.read().await.get_templates())
    }
}

axis_command! {
    /// Get templates for a specific hook type
    pub async fn get_hook_templates_for_type(
        state,
        hook_type: GitHookType,
    ) -> Result<Vec<HookTemplate>> {
        Ok(state
            .get_git_service()?
            .read()
            .await
            .get_templates_for_type(hook_type))
    }
}
