use crate::error::Result;
use crate::models::{BisectMarkType, BisectResult, BisectStartOptions, BisectState};

axis_command! {
    /// Start a bisect session
    pub async fn bisect_start(
        state,
        options: BisectStartOptions,
    ) -> Result<BisectResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard
            .bisect_start(options.bad_commit.as_deref(), &options.good_commit)
            .await?;

        if result.success {
            let bisect_state = guard.get_bisect_state().await?;
            drop(guard);
            Ok(BisectResult {
                success: true,
                state: bisect_state,
                message: result.stdout.trim().to_string(),
            })
        } else {
            Ok(BisectResult {
                success: false,
                state: BisectState::default(),
                message: result.stderr.trim().to_string(),
            })
        }
    }
}

axis_command! {
    /// Mark a commit during bisect
    pub async fn bisect_mark(
        state,
        mark: BisectMarkType,
        commit: Option<String>,
    ) -> Result<BisectResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = match mark {
            BisectMarkType::Good => guard.bisect_good(commit.as_deref()).await?,
            BisectMarkType::Bad => guard.bisect_bad(commit.as_deref()).await?,
            BisectMarkType::Skip => guard.bisect_skip(commit.as_deref()).await?,
        };

        // Check if bisect is complete (found the first bad commit)
        let output = format!("{}{}", result.stdout, result.stderr);
        let first_bad = if output.contains("is the first bad commit") {
            // Parse the commit from the output
            output
                .lines()
                .find(|l| l.ends_with("is the first bad commit"))
                .and_then(|l| l.split_whitespace().next())
                .map(std::string::ToString::to_string)
        } else {
            None
        };

        let mut bisect_state = guard.get_bisect_state().await?;
        drop(guard);
        bisect_state.first_bad_commit = first_bad;

        Ok(BisectResult {
            success: result.success || bisect_state.first_bad_commit.is_some(),
            state: bisect_state,
            message: output.trim().to_string(),
        })
    }
}

axis_command! {
    /// Reset/end the bisect session
    pub async fn bisect_reset(
        state,
        commit: Option<String>,
    ) -> Result<BisectResult> {
        let result = state
            .get_git_service()?
            .write()
            .await
            .bisect_reset(commit.as_deref())
            .await?;

        Ok(BisectResult {
            success: result.success,
            state: BisectState::default(),
            message: if result.success {
                "Bisect session ended".to_string()
            } else {
                result.stderr.trim().to_string()
            },
        })
    }
}

axis_command! {
    /// Get current bisect state
    pub async fn bisect_state(state) -> Result<BisectState> {
        state
            .get_git_service()?
            .read()
            .await
            .get_bisect_state()
            .await
    }
}

axis_command! {
    /// Get bisect log
    pub async fn bisect_log(state) -> Result<String> {
        let result = state.get_git_service()?.read().await.bisect_log().await?;
        Ok(result.stdout)
    }
}
