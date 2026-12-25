use crate::error::Result;
use crate::models::{ActionContext, ActionExecutionResult, ActionVariables, CustomAction};
use crate::services::CustomActionsService;

axis_command! {
    /// List all global actions
    pub async fn list_global_actions(state) -> Result<Vec<CustomAction>> {
        CustomActionsService::read_global_actions(&state.app_data_dir()?)
    }
}

axis_command! {
    /// Save a global action (create or update)
    pub async fn save_global_action(state, action: CustomAction) -> Result<()> {
        CustomActionsService::save_global_action(&state.app_data_dir()?, action)
    }
}

axis_command! {
    /// Delete a global action
    pub async fn delete_global_action(state, action_id: String) -> Result<()> {
        CustomActionsService::delete_global_action(&state.app_data_dir()?, &action_id)
    }
}

axis_command! {
    /// List all repository-specific actions
    pub async fn list_repo_actions(state) -> Result<Vec<CustomAction>> {
        let repo_path = state.ensure_repository_open()?;
        CustomActionsService::read_repo_actions(&repo_path)
    }
}

axis_command! {
    /// Save a repository-specific action (create or update)
    pub async fn save_repo_action(state, action: CustomAction) -> Result<()> {
        let repo_path = state.ensure_repository_open()?;
        CustomActionsService::save_repo_action(&repo_path, action)
    }
}

axis_command! {
    /// Delete a repository-specific action
    pub async fn delete_repo_action(state, action_id: String) -> Result<()> {
        let repo_path = state.ensure_repository_open()?;
        CustomActionsService::delete_repo_action(&repo_path, &action_id)
    }
}

axis_command! {
    /// Get all actions for a specific context (merged global + repo)
    pub async fn get_actions_for_context(
        state,
        context: ActionContext,
    ) -> Result<Vec<CustomAction>> {
        let global_actions = CustomActionsService::read_global_actions(&state.app_data_dir()?)?;

        let repo_actions = if let Ok(repo_path) = state.ensure_repository_open() {
            CustomActionsService::read_repo_actions(&repo_path)?
        } else {
            Vec::new()
        };

        let merged = CustomActionsService::merge_actions(global_actions, repo_actions);
        let filtered = CustomActionsService::filter_by_context(&merged, context);

        Ok(filtered)
    }
}

axis_command! {
    /// Get all actions (merged global + repo, unfiltered)
    pub async fn get_all_actions(state) -> Result<Vec<CustomAction>> {
        let global_actions = CustomActionsService::read_global_actions(&state.app_data_dir()?)?;

        let repo_actions = if let Ok(repo_path) = state.ensure_repository_open() {
            CustomActionsService::read_repo_actions(&repo_path)?
        } else {
            Vec::new()
        };

        Ok(CustomActionsService::merge_actions(
            global_actions,
            repo_actions,
        ))
    }
}

axis_command! {
    /// Execute a custom action
    pub async fn execute_custom_action(
        state,
        action_id: String,
        variables: ActionVariables,
    ) -> Result<ActionExecutionResult> {
        // Find the action
        let global_actions = CustomActionsService::read_global_actions(&state.app_data_dir()?)?;
        let repo_actions = if let Ok(repo_path) = state.ensure_repository_open() {
            CustomActionsService::read_repo_actions(&repo_path)?
        } else {
            Vec::new()
        };

        let all_actions = CustomActionsService::merge_actions(global_actions, repo_actions);

        let action = all_actions
            .into_iter()
            .find(|a| a.id == action_id)
            .ok_or_else(|| crate::error::AxisError::Other(format!("Action not found: {action_id}")))?;

        CustomActionsService::execute(&action, &variables).await
    }
}
