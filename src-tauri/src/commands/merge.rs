use crate::error::{AxisError, Result};
use crate::models::{
    CherryPickOptions, CherryPickResult, ConflictContent, ConflictResolution, ConflictedFile,
    InteractiveRebaseEntry, InteractiveRebaseOptions, InteractiveRebasePreview, MergeOptions,
    MergeResult, MergeType, OperationState, RebaseAction, RebaseOntoOptions, RebaseOptions,
    RebasePreview, RebaseProgress, RebaseResult, ResetOptions, RevertOptions, RevertResult,
};
use crate::services::{resolve_repo_relative_path, HookProgressEmitter};
use std::fs;

// ==================== Merge Commands ====================

axis_command! {
    /// Merge a branch into the current branch
    pub async fn merge_branch(
        state,
        options: MergeOptions,
    ) -> Result<MergeResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard
            .merge(
                &options.branch,
                options.message.as_deref(),
                options.no_ff,
                options.squash,
                options.ff_only,
                options.no_commit,
            )
            .await?;

        let merge_result = if result.success {
            // Determine merge type from output
            let merge_type = if result.stdout.contains("Already up to date") {
                MergeType::UpToDate
            } else if result.stdout.contains("Fast-forward") {
                MergeType::FastForward
            } else {
                MergeType::Normal
            };

            MergeResult {
                success: true,
                merge_type,
                commit_oid: None,
                conflicts: Vec::new(),
                message: result.stdout.trim().to_string(),
            }
        } else if result.stdout.contains("CONFLICT") || result.stderr.contains("Automatic merge failed")
        {
            // Merge has conflicts
            let conflicts = guard.get_conflicted_files_enriched().await?;

            MergeResult {
                success: false,
                merge_type: MergeType::Conflicted,
                commit_oid: None,
                conflicts,
                message: "Merge conflicts detected. Please resolve conflicts and commit.".to_string(),
            }
        } else {
            return Err(AxisError::Other(format!(
                "Merge failed: {}",
                result.stderr.trim()
            )));
        };

        // Run post-merge hook if merge was successful (informational, don't fail)
        if merge_result.success && !settings.bypass_hooks {
            let host = state.host()?;
            let emitter = HookProgressEmitter::new(host, state.progress_registry());
            let is_squash = options.squash;
            let hook_result = guard.run_post_merge(is_squash, Some(&emitter)).await;
            if !hook_result.skipped && !hook_result.success {
                log::warn!("post-merge hook failed: {}", hook_result.stderr);
            }
        }

        drop(guard);

        Ok(merge_result)
    }
}

axis_command! {
    /// Abort an in-progress merge
    pub async fn merge_abort(state) -> Result<()> {
        state.get_git_service()?.write().await.merge_abort().await?;
        Ok(())
    }
}

axis_command! {
    /// Continue a merge after resolving conflicts
    pub async fn merge_continue(state) -> Result<MergeResult> {
        let result = state
            .get_git_service()?
            .write()
            .await
            .merge_continue()
            .await?;

        Ok(MergeResult {
            success: result.success,
            merge_type: MergeType::Normal,
            commit_oid: None,
            conflicts: Vec::new(),
            message: if result.success {
                "Merge completed successfully.".to_string()
            } else {
                result.stderr.trim().to_string()
            },
        })
    }
}

// ==================== Rebase Commands ====================

axis_command! {
    /// Start a rebase onto a target branch
    pub async fn rebase_branch(
        state,
        options: RebaseOptions,
        bypass_hooks: Option<bool>,
    ) -> Result<RebaseResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;

        // Use explicit bypass_hooks param if provided, otherwise use settings
        let skip_hooks = bypass_hooks.unwrap_or(settings.bypass_hooks);

        let guard = git_service.write().await;

        // Get current branch name for pre-rebase hook
        let current_branch = guard.get_current_branch().await;

        // Run pre-rebase hook (can abort)
        if !skip_hooks {
            let host = state.host()?;
            let emitter = HookProgressEmitter::new(host, state.progress_registry());
            let hook_result = guard
                .run_pre_rebase(&options.onto, current_branch.as_deref(), Some(&emitter))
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
                    "Hook 'pre-rebase' failed:\n{}",
                    output.trim()
                )));
            }
        }

        let result = guard.rebase(&options.onto, options.interactive).await?;

        if result.success {
            Ok(RebaseResult {
                success: true,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts: Vec::new(),
                message: result.stdout.trim().to_string(),
            })
        } else if result.stdout.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(RebaseResult {
                success: false,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts,
                message: "Rebase conflicts detected. Please resolve conflicts and continue."
                    .to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Rebase failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

axis_command! {
    /// Rebase commits onto a new base (git rebase --onto)
    pub async fn rebase_onto(
        state,
        options: RebaseOntoOptions,
        bypass_hooks: Option<bool>,
    ) -> Result<RebaseResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;
        let skip_hooks = bypass_hooks.unwrap_or(settings.bypass_hooks);

        let guard = git_service.write().await;

        // Get current branch name for pre-rebase hook
        let current_branch = guard.get_current_branch().await;

        // Run pre-rebase hook (can abort)
        if !skip_hooks {
            let host = state.host()?;
            let emitter = HookProgressEmitter::new(host, state.progress_registry());
            let hook_result = guard
                .run_pre_rebase(&options.new_base, current_branch.as_deref(), Some(&emitter))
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
                    "Hook 'pre-rebase' failed:\n{}",
                    output.trim()
                )));
            }
        }

        let result = guard
            .rebase_onto(
                &options.new_base,
                &options.old_base,
                options.branch.as_deref(),
            )
            .await?;

        if result.success {
            Ok(RebaseResult {
                success: true,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts: Vec::new(),
                message: result.stdout.trim().to_string(),
            })
        } else if result.stdout.contains("CONFLICT") || result.stderr.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(RebaseResult {
                success: false,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts,
                message: "Rebase conflicts detected. Please resolve conflicts and continue."
                    .to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Rebase onto failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

axis_command! {
    /// Abort an in-progress rebase
    pub async fn rebase_abort(state) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .rebase_abort()
            .await?;
        Ok(())
    }
}

axis_command! {
    /// Continue a rebase after resolving conflicts
    pub async fn rebase_continue(state) -> Result<RebaseResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard.rebase_continue().await?;

        if result.success {
            Ok(RebaseResult {
                success: true,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts: Vec::new(),
                message: "Rebase continued successfully.".to_string(),
            })
        } else if result.stdout.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(RebaseResult {
                success: false,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts,
                message: "More conflicts detected. Please resolve and continue.".to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Rebase continue failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

axis_command! {
    /// Skip the current commit during rebase
    pub async fn rebase_skip(state) -> Result<RebaseResult> {
        let result = state.get_git_service()?.write().await.rebase_skip().await?;

        Ok(RebaseResult {
            success: result.success,
            commits_rebased: 0,
            current_commit: None,
            total_commits: None,
            conflicts: Vec::new(),
            message: if result.success {
                "Commit skipped.".to_string()
            } else {
                result.stderr.trim().to_string()
            },
        })
    }
}

axis_command! {
    /// Get preview information for a rebase operation
    pub async fn get_rebase_preview(
        state,
        onto: String,
    ) -> Result<RebasePreview> {
        state
            .get_git_service()?
            .read()
            .await
            .get_rebase_preview(&onto)
            .await
    }
}

axis_command! {
    /// Get interactive rebase preview with entries prepared for editing
    pub async fn get_interactive_rebase_preview(
        state,
        onto: String,
    ) -> Result<InteractiveRebasePreview> {
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;
        let preview = guard.get_rebase_preview(&onto).await?;

        drop(guard);

        // Convert commits to interactive entries with default 'pick' action
        let entries: Vec<InteractiveRebaseEntry> = preview
            .commits_to_rebase
            .iter()
            .enumerate()
            .map(|(i, commit)| InteractiveRebaseEntry {
                action: RebaseAction::Pick,
                short_oid: commit.short_oid.clone(),
                oid: commit.oid.clone(),
                summary: commit.summary.clone(),
                original_index: i,
            })
            .collect();

        Ok(InteractiveRebasePreview { preview, entries })
    }
}

axis_command! {
    /// Start an interactive rebase with pre-configured actions
    pub async fn interactive_rebase(
        state,
        options: InteractiveRebaseOptions,
        bypass_hooks: Option<bool>,
    ) -> Result<RebaseResult> {
        let settings = state.get_settings().await?;
        let git_service = state.get_git_service()?;
        let skip_hooks = bypass_hooks.unwrap_or(settings.bypass_hooks);

        let guard = git_service.write().await;

        // Get current branch for pre-rebase hook
        let current_branch = guard.get_current_branch().await;

        // Run pre-rebase hook
        if !skip_hooks {
            let host = state.host()?;
            let emitter = HookProgressEmitter::new(host, state.progress_registry());
            let hook_result = guard
                .run_pre_rebase(&options.onto, current_branch.as_deref(), Some(&emitter))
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
                    "Hook 'pre-rebase' failed:\n{}",
                    output.trim()
                )));
            }
        }

        // Count non-dropped commits
        let commits_count = options
            .entries
            .iter()
            .filter(|e| e.action != RebaseAction::Drop)
            .count();

        // Execute interactive rebase
        let result = guard
            .interactive_rebase(&options.onto, &options.entries, options.autosquash)
            .await?;

        if result.success {
            Ok(RebaseResult {
                success: true,
                commits_rebased: commits_count,
                current_commit: None,
                total_commits: Some(options.entries.len()),
                conflicts: Vec::new(),
                message: result.stdout.trim().to_string(),
            })
        } else if result.stdout.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(RebaseResult {
                success: false,
                commits_rebased: 0,
                current_commit: None,
                total_commits: Some(options.entries.len()),
                conflicts,
                message: "Rebase conflicts detected. Please resolve conflicts and continue."
                    .to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Interactive rebase failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

axis_command! {
    /// Get detailed rebase progress
    pub async fn get_rebase_progress(state) -> Result<Option<RebaseProgress>> {
        state.get_git_service()?.read().await.get_rebase_progress()
    }
}

axis_command! {
    /// Continue rebase with a new commit message (for Reword action)
    pub async fn rebase_continue_with_message(
        state,
        message: String,
    ) -> Result<RebaseResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard.rebase_continue_with_message(&message).await?;

        if result.success {
            Ok(RebaseResult {
                success: true,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts: Vec::new(),
                message: "Rebase continued successfully.".to_string(),
            })
        } else if result.stdout.contains("CONFLICT") || result.stderr.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(RebaseResult {
                success: false,
                commits_rebased: 0,
                current_commit: None,
                total_commits: None,
                conflicts,
                message: "Conflicts detected. Please resolve and continue.".to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Rebase continue failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

// ==================== Cherry-pick Commands ====================

axis_command! {
    /// Cherry-pick commits
    pub async fn cherry_pick(
        state,
        options: CherryPickOptions,
    ) -> Result<CherryPickResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let mut all_success = true;
        let mut all_conflicts = Vec::new();
        let commit_oids = Vec::new();

        for commit in &options.commits {
            let result = guard.cherry_pick(commit, options.no_commit).await?;

            if !result.success {
                all_success = false;
                if result.stdout.contains("CONFLICT") {
                    all_conflicts.extend(guard.get_conflicted_files_enriched().await?);
                    break; // Stop on first conflict
                }
                return Err(AxisError::Other(format!(
                    "Cherry-pick failed: {}",
                    result.stderr.trim()
                )));
            }
        }

        drop(guard);

        Ok(CherryPickResult {
            success: all_success,
            commit_oids,
            conflicts: all_conflicts,
            message: if all_success {
                format!(
                    "Successfully cherry-picked {} commit(s).",
                    options.commits.len()
                )
            } else {
                "Cherry-pick has conflicts. Please resolve and continue.".to_string()
            },
        })
    }
}

axis_command! {
    /// Abort an in-progress cherry-pick
    pub async fn cherry_pick_abort(state) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .cherry_pick_abort()
            .await?;
        Ok(())
    }
}

axis_command! {
    /// Continue cherry-pick after resolving conflicts
    pub async fn cherry_pick_continue(state) -> Result<CherryPickResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard.cherry_pick_continue().await?;

        if result.success {
            Ok(CherryPickResult {
                success: true,
                commit_oids: Vec::new(),
                conflicts: Vec::new(),
                message: "Cherry-pick completed successfully.".to_string(),
            })
        } else if result.stdout.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(CherryPickResult {
                success: false,
                commit_oids: Vec::new(),
                conflicts,
                message: "More conflicts detected. Please resolve and continue.".to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Cherry-pick continue failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

axis_command! {
    /// Skip the current commit during cherry-pick
    pub async fn cherry_pick_skip(state) -> Result<CherryPickResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let result = guard.cherry_pick_skip().await?;

        if result.success {
            Ok(CherryPickResult {
                success: true,
                commit_oids: Vec::new(),
                conflicts: Vec::new(),
                message: "Commit skipped.".to_string(),
            })
        } else if result.stdout.contains("CONFLICT") {
            let conflicts = guard.get_conflicted_files_enriched().await?;

            drop(guard);

            Ok(CherryPickResult {
                success: false,
                commit_oids: Vec::new(),
                conflicts,
                message: "More conflicts detected. Please resolve and continue.".to_string(),
            })
        } else {
            Err(AxisError::Other(format!(
                "Cherry-pick skip failed: {}",
                result.stderr.trim()
            )))
        }
    }
}

// ==================== Revert Commands ====================

axis_command! {
    /// Revert commits
    pub async fn revert_commits(
        state,
        options: RevertOptions,
    ) -> Result<RevertResult> {
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        let mut all_success = true;
        let mut all_conflicts = Vec::new();

        for commit in &options.commits {
            let result = guard.revert(commit, options.no_commit).await?;

            if !result.success {
                all_success = false;
                if result.stdout.contains("CONFLICT") {
                    all_conflicts.extend(guard.get_conflicted_files_enriched().await?);
                    break;
                }
                return Err(AxisError::Other(format!(
                    "Revert failed: {}",
                    result.stderr.trim()
                )));
            }
        }

        drop(guard);

        Ok(RevertResult {
            success: all_success,
            commit_oids: Vec::new(),
            conflicts: all_conflicts,
            message: if all_success {
                format!("Successfully reverted {} commit(s).", options.commits.len())
            } else {
                "Revert has conflicts. Please resolve and continue.".to_string()
            },
        })
    }
}

axis_command! {
    /// Abort an in-progress revert
    pub async fn revert_abort(state) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .revert_abort()
            .await?;
        Ok(())
    }
}

axis_command! {
    /// Continue revert after resolving conflicts
    pub async fn revert_continue(state) -> Result<RevertResult> {
        let result = state
            .get_git_service()?
            .write()
            .await
            .revert_continue()
            .await?;

        Ok(RevertResult {
            success: result.success,
            commit_oids: Vec::new(),
            conflicts: Vec::new(),
            message: if result.success {
                "Revert completed successfully.".to_string()
            } else {
                result.stderr.trim().to_string()
            },
        })
    }
}

// ==================== Conflict Resolution Commands ====================

axis_command! {
    /// Get list of conflicted files
    pub async fn get_conflicted_files(state) -> Result<Vec<ConflictedFile>> {
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;
        guard.get_conflicted_files_enriched().await
    }
}

axis_command! {
    /// Get three-way content for a conflicted file
    pub async fn get_conflict_content(
        state,
        path: String,
    ) -> Result<ConflictContent> {
        let repo_path = state.ensure_repository_open()?;
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;

        let base = guard.get_conflict_base(&path).await.ok();
        let ours = guard.get_conflict_ours(&path).await.ok();
        let theirs = guard.get_conflict_theirs(&path).await.ok();

        drop(guard);

        // Read current working tree content
        let (_, merged_path) = resolve_repo_relative_path(&repo_path, &path)?;
        let merged = fs::read_to_string(merged_path)?;

        Ok(ConflictContent {
            path,
            base,
            ours,
            theirs,
            merged,
        })
    }
}

axis_command! {
    /// Resolve a conflict by choosing a version
    pub async fn resolve_conflict(
        state,
        path: String,
        resolution: ConflictResolution,
        custom_content: Option<String>,
    ) -> Result<()> {
        let repo_path = state.ensure_repository_open()?;
        let git_service = state.get_git_service()?;
        let guard = git_service.write().await;

        match resolution {
            ConflictResolution::Ours => {
                guard
                    .resolve_with_version(&path, crate::services::ConflictVersion::Ours)
                    .await?;
            }
            ConflictResolution::Theirs => {
                guard
                    .resolve_with_version(&path, crate::services::ConflictVersion::Theirs)
                    .await?;
            }
            ConflictResolution::Merged => {
                // Write the custom content
                if let Some(content) = custom_content {
                    let (_, merged_path) = resolve_repo_relative_path(&repo_path, &path)?;
                    fs::write(merged_path, content)?;
                    guard.mark_resolved(&path).await?;
                } else {
                    return Err(AxisError::Other(
                        "Custom content required for merged resolution".to_string(),
                    ));
                }
            }
        }

        drop(guard);

        Ok(())
    }
}

axis_command! {
    /// Mark a file as resolved
    pub async fn mark_conflict_resolved(
        state,
        path: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .mark_resolved(&path)
            .await?;
        Ok(())
    }
}

axis_command! {
    /// Mark a file as unresolved (restore conflict markers)
    pub async fn mark_conflict_unresolved(
        state,
        path: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .mark_unresolved(&path)
            .await?;
        Ok(())
    }
}

// ==================== Operation State Commands ====================

axis_command! {
    /// Get the current operation in progress
    pub async fn get_operation_state(state) -> Result<OperationState> {
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;

        let result = if guard.is_rebasing()? {
            let progress = guard.get_rebase_progress()?;
            match progress {
                Some(p) => OperationState::Rebasing {
                    onto: p.onto,
                    current: Some(p.current_step),
                    total: Some(p.total_steps),
                    paused_action: p.paused_action,
                    head_name: p.head_name,
                },
                None => OperationState::Rebasing {
                    onto: None,
                    current: None,
                    total: None,
                    paused_action: None,
                    head_name: None,
                },
            }
        } else if guard.is_merging()? {
            OperationState::Merging { branch: None }
        } else if guard.is_cherry_picking()? {
            OperationState::CherryPicking { commit: None }
        } else if guard.is_reverting()? {
            OperationState::Reverting { commit: None }
        } else if guard.is_bisecting()? {
            let bisect_state = guard.get_bisect_state().await?;
            OperationState::Bisecting {
                current_commit: bisect_state.current_commit,
                steps_remaining: bisect_state.steps_remaining,
            }
        } else {
            OperationState::None
        };

        drop(guard);
        Ok(result)
    }
}

// ==================== Reset Commands ====================

axis_command! {
    /// Reset the repository to a specific commit
    pub async fn reset_to_commit(
        state,
        options: ResetOptions,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .reset(&options.target, options.mode)
            .await?;
        Ok(())
    }
}
