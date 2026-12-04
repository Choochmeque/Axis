use crate::error::Result;
use crate::models::{
    GitFlowBranchType, GitFlowConfig, GitFlowFinishOptions, GitFlowInitOptions, GitFlowResult,
};

// ==================== Git-flow Commands ====================

axis_command! {
    /// Check if git-flow is initialized
    pub async fn gitflow_is_initialized(state) -> Result<bool> {
        state
            .get_git_service()?
            .read()
            .await
            .gitflow_is_initialized()
            .await
    }
}

axis_command! {
    /// Get git-flow configuration
    pub async fn gitflow_config(state) -> Result<Option<GitFlowConfig>> {
        state.get_git_service()?.read().await.gitflow_config().await
    }
}

axis_command! {
    /// Initialize git-flow
    pub async fn gitflow_init(
        state,
        options: GitFlowInitOptions,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_init(&options)
            .await
    }
}

axis_command! {
    /// Start a feature branch
    pub async fn gitflow_feature_start(
        state,
        name: String,
        base: Option<String>,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_start(GitFlowBranchType::Feature, &name, base.as_deref())
            .await
    }
}

axis_command! {
    /// Finish a feature branch
    pub async fn gitflow_feature_finish(
        state,
        name: String,
        options: GitFlowFinishOptions,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_finish(GitFlowBranchType::Feature, &name, &options)
            .await
    }
}

axis_command! {
    /// Publish a feature branch
    pub async fn gitflow_feature_publish(
        state,
        name: String,
    ) -> Result<GitFlowResult> {
        let ssh_creds = state.resolve_ssh_credentials("origin").await?;
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_publish(GitFlowBranchType::Feature, &name, ssh_creds)
            .await
    }
}

axis_command! {
    /// List feature branches
    pub async fn gitflow_feature_list(state) -> Result<Vec<String>> {
        state
            .get_git_service()?
            .read()
            .await
            .gitflow_list(GitFlowBranchType::Feature)
            .await
    }
}

axis_command! {
    /// Start a release branch
    pub async fn gitflow_release_start(
        state,
        name: String,
        base: Option<String>,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_start(GitFlowBranchType::Release, &name, base.as_deref())
            .await
    }
}

axis_command! {
    /// Finish a release branch
    pub async fn gitflow_release_finish(
        state,
        name: String,
        options: GitFlowFinishOptions,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_finish(GitFlowBranchType::Release, &name, &options)
            .await
    }
}

axis_command! {
    /// Publish a release branch
    pub async fn gitflow_release_publish(
        state,
        name: String,
    ) -> Result<GitFlowResult> {
        let ssh_creds = state.resolve_ssh_credentials("origin").await?;
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_publish(GitFlowBranchType::Release, &name, ssh_creds)
            .await
    }
}

axis_command! {
    /// List release branches
    pub async fn gitflow_release_list(state) -> Result<Vec<String>> {
        state
            .get_git_service()?
            .read()
            .await
            .gitflow_list(GitFlowBranchType::Release)
            .await
    }
}

axis_command! {
    /// Start a hotfix branch
    pub async fn gitflow_hotfix_start(
        state,
        name: String,
        base: Option<String>,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_start(GitFlowBranchType::Hotfix, &name, base.as_deref())
            .await
    }
}

axis_command! {
    /// Finish a hotfix branch
    pub async fn gitflow_hotfix_finish(
        state,
        name: String,
        options: GitFlowFinishOptions,
    ) -> Result<GitFlowResult> {
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_finish(GitFlowBranchType::Hotfix, &name, &options)
            .await
    }
}

axis_command! {
    /// Publish a hotfix branch
    pub async fn gitflow_hotfix_publish(
        state,
        name: String,
    ) -> Result<GitFlowResult> {
        let ssh_creds = state.resolve_ssh_credentials("origin").await?;
        state
            .get_git_service()?
            .write()
            .await
            .gitflow_publish(GitFlowBranchType::Hotfix, &name, ssh_creds)
            .await
    }
}

axis_command! {
    /// List hotfix branches
    pub async fn gitflow_hotfix_list(state) -> Result<Vec<String>> {
        state
            .get_git_service()?
            .read()
            .await
            .gitflow_list(GitFlowBranchType::Hotfix)
            .await
    }
}
