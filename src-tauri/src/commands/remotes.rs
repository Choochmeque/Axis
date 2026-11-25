use crate::error::{AxisError, Result};
use crate::events::{GitOperationType, ProgressStage};
use crate::models::{
    FetchOptions, FetchResult, ListRemoteOptions, PullOptions, PushOptions, PushResult, Remote,
};
use crate::services::{HookProgressEmitter, ProgressContext};

axis_command! {
    pub async fn list_remotes(
        state,
        options: Option<ListRemoteOptions>,
    ) -> Result<Vec<Remote>> {
        state
            .get_git_service()?
            .read()
            .await
            .list_remotes(options.unwrap_or_default())
            .await
    }
}

axis_command! {
    pub async fn get_remote(
        state,
        name: String,
    ) -> Result<Remote> {
        state
            .get_git_service()?
            .read()
            .await
            .get_remote(&name)
            .await
    }
}

axis_command! {
    pub async fn add_remote(
        state,
        name: String,
        url: String,
    ) -> Result<Remote> {
        state
            .get_git_service()?
            .write()
            .await
            .add_remote(&name, &url)
            .await
    }
}

axis_command! {
    pub async fn remove_remote(
        state,
        name: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .remove_remote(&name)
            .await
    }
}

axis_command! {
    pub async fn rename_remote(
        state,
        old_name: String,
        new_name: String,
    ) -> Result<Vec<String>> {
        state
            .get_git_service()?
            .write()
            .await
            .rename_remote(&old_name, &new_name)
            .await
    }
}

axis_command! {
    pub async fn set_remote_url(
        state,
        name: String,
        url: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .set_remote_url(&name, &url)
            .await
    }
}

axis_command! {
    pub async fn set_remote_push_url(
        state,
        name: String,
        url: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .set_remote_push_url(&name, &url)
            .await
    }
}

axis_command! {
    pub async fn fetch_remote(
        state,
        remote_name: String,
        options: FetchOptions,
    ) -> Result<FetchResult> {
        let host = state.host()?;
        let ssh_creds = state.resolve_ssh_credentials(&remote_name).await?;
        let ctx = ProgressContext::new(host, state.progress_registry());

        ctx.emit(GitOperationType::Fetch, ProgressStage::Connecting, None);

        let cb = ctx.make_receive_callback(GitOperationType::Fetch);
        let result = state
            .get_git_service()?
            .write()
            .await
            .fetch(&remote_name, &options, None, Some(cb), ssh_creds)
            .await;

        ctx.handle_result(&result, GitOperationType::Fetch);

        result
    }
}

axis_command! {
    pub async fn push_remote(
        state,
        remote_name: String,
        refspecs: Vec<String>,
        options: PushOptions,
        bypass_hooks: Option<bool>,
    ) -> Result<PushResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;
        let ssh_creds = state.resolve_ssh_credentials(&remote_name).await?;

        // Use explicit bypass_hooks param if provided, otherwise use settings
        let skip_hooks = bypass_hooks.unwrap_or(settings.bypass_hooks);

        let host = state.host()?;

        // Run pre-push hook (can abort)
        if !skip_hooks {
            // Get remote URL for the hook
            let remote_url = git_service
                .read()
                .await
                .get_remote(&remote_name)
                .await
                .ok()
                .and_then(|r| r.url)
                .unwrap_or_default();

            let refs_stdin = git_service
                .read()
                .await
                .build_push_refs_stdin(&remote_name, &refspecs)
                .await;

            let emitter = HookProgressEmitter::new(host.clone(), state.progress_registry());
            let hook_result = git_service
                .write()
                .await
                .run_pre_push(&remote_name, &remote_url, &refs_stdin, Some(&emitter))
                .await;

            if hook_result.is_cancelled() {
                return Err(AxisError::Other("Hook cancelled by user".into()));
            }

            if !hook_result.skipped && !hook_result.success {
                let output = if hook_result.stderr.is_empty() {
                    &hook_result.stdout
                } else {
                    &hook_result.stderr
                };
                return Err(AxisError::Other(format!(
                    "Hook 'pre-push' failed:\n{}",
                    output.trim()
                )));
            }
        }
        let ctx = ProgressContext::new(host, state.progress_registry());

        ctx.emit(GitOperationType::Push, ProgressStage::Connecting, None);

        let cb = ctx.make_send_callback(GitOperationType::Push);
        let result = git_service
            .write()
            .await
            .push(&remote_name, &refspecs, &options, Some(cb), ssh_creds)
            .await;

        ctx.handle_result(&result, GitOperationType::Push);

        result
    }
}

axis_command! {
    pub async fn push_current_branch(
        state,
        remote_name: String,
        options: PushOptions,
        bypass_hooks: Option<bool>,
    ) -> Result<PushResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;
        let ssh_creds = state.resolve_ssh_credentials(&remote_name).await?;

        // Use explicit bypass_hooks param if provided, otherwise use settings
        let skip_hooks = bypass_hooks.unwrap_or(settings.bypass_hooks);

        let host = state.host()?;

        // Run pre-push hook (can abort)
        if !skip_hooks {
            // Get current branch name
            let current_branch = git_service.read().await.get_current_branch().await;

            if let Some(branch) = &current_branch {
                // Get remote URL for the hook
                let remote_url = git_service
                    .read()
                    .await
                    .get_remote(&remote_name)
                    .await
                    .ok()
                    .and_then(|r| r.url)
                    .unwrap_or_default();

                let refspecs = vec![branch.clone()];
                let refs_stdin = git_service
                    .read()
                    .await
                    .build_push_refs_stdin(&remote_name, &refspecs)
                    .await;

                let emitter = HookProgressEmitter::new(host.clone(), state.progress_registry());
                let hook_result = git_service
                    .write()
                    .await
                    .run_pre_push(&remote_name, &remote_url, &refs_stdin, Some(&emitter))
                    .await;

                if hook_result.is_cancelled() {
                    return Err(AxisError::Other("Hook cancelled by user".into()));
                }

                if !hook_result.skipped && !hook_result.success {
                    let output = if hook_result.stderr.is_empty() {
                        &hook_result.stdout
                    } else {
                        &hook_result.stderr
                    };
                    return Err(AxisError::Other(format!(
                        "Hook 'pre-push' failed:\n{}",
                        output.trim()
                    )));
                }
            }
        }
        let ctx = ProgressContext::new(host, state.progress_registry());

        ctx.emit(GitOperationType::Push, ProgressStage::Connecting, None);

        let cb = ctx.make_send_callback(GitOperationType::Push);
        let result = git_service
            .write()
            .await
            .push_current_branch(&remote_name, &options, Some(cb), ssh_creds)
            .await;

        ctx.handle_result(&result, GitOperationType::Push);

        result
    }
}

axis_command! {
    pub async fn pull_remote(
        state,
        remote_name: String,
        branch_name: String,
        options: PullOptions,
    ) -> Result<()> {
        let host = state.host()?;
        let ssh_creds = state.resolve_ssh_credentials(&remote_name).await?;
        let ctx = ProgressContext::new(host, state.progress_registry());

        ctx.emit(GitOperationType::Pull, ProgressStage::Connecting, None);

        let cb = ctx.make_receive_callback(GitOperationType::Pull);
        let result = state
            .get_git_service()?
            .write()
            .await
            .pull(&remote_name, &branch_name, &options, Some(cb), ssh_creds)
            .await;

        ctx.handle_result(&result, GitOperationType::Pull);

        result
    }
}

axis_command! {
    pub async fn fetch_all(state) -> Result<Vec<FetchResult>> {
        let host = state.host()?;
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let remotes = guard.list_remotes(ListRemoteOptions::default()).await?;
        let options = FetchOptions::default();

        let mut results = Vec::new();
        let mut errors = Vec::new();
        for remote in remotes {
            let ssh_creds = state.resolve_ssh_credentials(&remote.name).await?;
            let ctx = ProgressContext::new(host.clone(), state.progress_registry());
            ctx.emit(GitOperationType::Fetch, ProgressStage::Connecting, None);

            let cb = ctx.make_receive_callback(GitOperationType::Fetch);
            let result = guard
                .fetch(&remote.name, &options, None, Some(cb), ssh_creds)
                .await;

            match result {
                Ok(fetch_result) => {
                    results.push(fetch_result);
                }
                Err(e) => {
                    log::error!("Failed to fetch from {}: {e}", remote.name);
                    errors.push(format!("{}: {e}", remote.name));
                }
            }
        }

        drop(guard);

        if results.is_empty() && !errors.is_empty() {
            return Err(AxisError::Other(format!(
                "Failed to fetch:\n{}",
                errors.join("\n")
            )));
        }

        Ok(results)
    }
}
