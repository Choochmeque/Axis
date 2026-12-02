use crate::error::Result;
use crate::models::{
    CiRunsPage, CommitStatus, CreateIssueOptions, CreatePrOptions, DetectedProvider,
    IntegrationLabel, IntegrationRepoInfo, IntegrationStatus, Issue, IssueDetail, IssueState,
    IssuesPage, ListRemoteOptions, MergePrOptions, NotificationsPage, PrState, ProviderType,
    PullRequest, PullRequestDetail, PullRequestsPage,
};
use crate::services::detect_provider;

// ============================================================================
// OAuth / Connection Commands
// ============================================================================

axis_command! {
    /// Start the OAuth flow for a provider
    pub async fn integration_start_oauth(
        state,
        provider: ProviderType,
    ) -> Result<()> {
        let service = state.integration_service()?;
        let host = state.host()?;
        service.start_oauth(provider, host.as_ref()).await
    }
}

axis_command! {
    /// Cancel an in-progress OAuth flow
    pub async fn integration_cancel_oauth(state) -> Result<()> {
        let service = state.integration_service()?;
        service.cancel_oauth().await;
        Ok(())
    }
}

axis_command! {
    pub async fn integration_is_connected(
        state,
        provider: ProviderType,
    ) -> Result<bool> {
        let service = state.integration_service()?;
        Ok(service.is_connected(provider).await)
    }
}

axis_command! {
    pub async fn integration_get_status(
        state,
        provider: ProviderType,
    ) -> Result<IntegrationStatus> {
        let service = state.integration_service()?;
        let provider_instance = service.get_provider(provider).await?;
        provider_instance.get_status().await
    }
}

axis_command! {
    pub async fn integration_disconnect(
        state,
        provider: ProviderType,
    ) -> Result<()> {
        let service = state.integration_service()?;
        service.disconnect(provider).await
    }
}

// ============================================================================
// Provider Detection Commands
// ============================================================================

axis_command! {
    pub async fn integration_detect_provider(
        state,
    ) -> Result<Option<DetectedProvider>> {
        let remotes = state
            .get_git_service()?
            .read()
            .await
            .list_remotes(ListRemoteOptions::default())
            .await?;

        // Try origin first, then any other remote
        let origin_url = remotes
            .iter()
            .find(|r| r.name == "origin")
            .and_then(|r| r.url.clone())
            .or_else(|| remotes.first().and_then(|r| r.url.clone()));

        Ok(origin_url.and_then(|url| detect_provider(&url)))
    }
}

// ============================================================================
// Repository Commands
// ============================================================================

axis_command! {
    pub async fn integration_get_repo_info(
        state,
        detected: DetectedProvider,
    ) -> Result<IntegrationRepoInfo> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .get_repo_info(&detected.owner, &detected.repo)
            .await
    }
}

// ============================================================================
// Pull Request Commands
// ============================================================================

axis_command! {
    pub async fn integration_list_prs(
        state,
        detected: DetectedProvider,
        pr_state: PrState,
        page: u32,
    ) -> Result<PullRequestsPage> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .list_pull_requests(&detected.owner, &detected.repo, pr_state, page)
            .await
    }
}

axis_command! {
    pub async fn integration_get_pr(
        state,
        detected: DetectedProvider,
        number: u32,
    ) -> Result<PullRequestDetail> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .get_pull_request(&detected.owner, &detected.repo, number)
            .await
    }
}

axis_command! {
    pub async fn integration_create_pr(
        state,
        detected: DetectedProvider,
        options: CreatePrOptions,
    ) -> Result<PullRequest> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .create_pull_request(&detected.owner, &detected.repo, options)
            .await
    }
}

axis_command! {
    pub async fn integration_merge_pr(
        state,
        detected: DetectedProvider,
        number: u32,
        options: MergePrOptions,
    ) -> Result<()> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .merge_pull_request(&detected.owner, &detected.repo, number, options)
            .await
    }
}

// ============================================================================
// Issue Commands
// ============================================================================

axis_command! {
    pub async fn integration_list_issues(
        state,
        detected: DetectedProvider,
        issue_state: IssueState,
        page: u32,
    ) -> Result<IssuesPage> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .list_issues(&detected.owner, &detected.repo, issue_state, page)
            .await
    }
}

axis_command! {
    pub async fn integration_get_issue(
        state,
        detected: DetectedProvider,
        number: u32,
    ) -> Result<IssueDetail> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .get_issue(&detected.owner, &detected.repo, number)
            .await
    }
}

axis_command! {
    pub async fn integration_create_issue(
        state,
        detected: DetectedProvider,
        options: CreateIssueOptions,
    ) -> Result<Issue> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .create_issue(&detected.owner, &detected.repo, options)
            .await
    }
}

// ============================================================================
// Label Commands
// ============================================================================

axis_command! {
    pub async fn integration_list_labels(
        state,
        detected: DetectedProvider,
    ) -> Result<Vec<IntegrationLabel>> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider.list_labels(&detected.owner, &detected.repo).await
    }
}

// ============================================================================
// CI/CD Commands
// ============================================================================

axis_command! {
    pub async fn integration_list_ci_runs(
        state,
        detected: DetectedProvider,
        page: u32,
    ) -> Result<CiRunsPage> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .list_ci_runs(&detected.owner, &detected.repo, page)
            .await
    }
}

axis_command! {
    pub async fn integration_get_commit_status(
        state,
        detected: DetectedProvider,
        sha: String,
    ) -> Result<CommitStatus> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .get_commit_status(&detected.owner, &detected.repo, &sha)
            .await
    }
}

// ============================================================================
// Notification Commands
// ============================================================================

axis_command! {
    pub async fn integration_list_notifications(
        state,
        detected: DetectedProvider,
        all: bool,
        page: u32,
    ) -> Result<NotificationsPage> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .list_notifications(&detected.owner, &detected.repo, all, page)
            .await
    }
}

axis_command! {
    pub async fn integration_mark_notification_read(
        state,
        provider: ProviderType,
        thread_id: String,
    ) -> Result<()> {
        let service = state.integration_service()?;
        let provider_instance = service.get_provider(provider).await?;
        provider_instance.mark_notification_read(&thread_id).await
    }
}

axis_command! {
    pub async fn integration_mark_all_notifications_read(
        state,
        detected: DetectedProvider,
    ) -> Result<()> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .mark_all_notifications_read(&detected.owner, &detected.repo)
            .await
    }
}

axis_command! {
    pub async fn integration_get_unread_count(
        state,
        detected: DetectedProvider,
    ) -> Result<u32> {
        let service = state.integration_service()?;
        let provider = service.get_provider(detected.provider).await?;
        provider
            .get_unread_count(&detected.owner, &detected.repo)
            .await
    }
}
