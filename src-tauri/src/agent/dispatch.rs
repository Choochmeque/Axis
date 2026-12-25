use super::{error_value, CommandFn};
use crate::error::AxisError;
use crate::state::AppState;
use serde_json::{json, Value};

/// Takes the same `crate::commands::<name>` paths as `collect_commands!` in `lib.rs`.
macro_rules! agent_commands {
    ($(crate::commands::$name:ident),* $(,)?) => {
        &[$((stringify!($name), crate::commands::$name::call as CommandFn)),*]
    };
}

static COMMANDS: &[(&str, CommandFn)] = agent_commands![
    // Repository commands
    crate::commands::open_repository,
    crate::commands::init_repository,
    crate::commands::clone_repository,
    crate::commands::close_repository,
    crate::commands::switch_active_repository,
    crate::commands::close_repository_path,
    crate::commands::get_repository_info,
    crate::commands::get_repository_status,
    crate::commands::get_commit_history,
    crate::commands::get_branches,
    crate::commands::get_commit,
    crate::commands::get_recent_repositories,
    crate::commands::remove_recent_repository,
    crate::commands::pin_repository,
    crate::commands::unpin_repository,
    crate::commands::open_url,
    crate::commands::cancel_operation,
    // Staging commands
    crate::commands::stage_file,
    crate::commands::stage_files,
    crate::commands::stage_all,
    crate::commands::unstage_file,
    crate::commands::unstage_files,
    crate::commands::unstage_all,
    crate::commands::discard_file,
    crate::commands::discard_unstaged,
    crate::commands::create_commit,
    crate::commands::amend_commit,
    crate::commands::get_user_signature,
    crate::commands::stage_hunk,
    crate::commands::unstage_hunk,
    crate::commands::discard_hunk,
    crate::commands::delete_file,
    crate::commands::check_files_for_lfs,
    // Diff commands
    crate::commands::get_diff,
    crate::commands::get_file_diff,
    // Branch commands
    crate::commands::create_branch,
    crate::commands::delete_branch,
    crate::commands::delete_remote_branch,
    crate::commands::rename_branch,
    crate::commands::checkout_branch,
    crate::commands::checkout_remote_branch,
    crate::commands::get_branch,
    crate::commands::set_branch_upstream,
    crate::commands::compare_branches,
    // Remote commands
    crate::commands::list_remotes,
    crate::commands::get_remote,
    crate::commands::add_remote,
    crate::commands::remove_remote,
    crate::commands::rename_remote,
    crate::commands::set_remote_url,
    crate::commands::set_remote_push_url,
    crate::commands::fetch_remote,
    crate::commands::push_remote,
    crate::commands::push_current_branch,
    crate::commands::pull_remote,
    crate::commands::fetch_all,
    // Graph commands
    crate::commands::build_graph,
    crate::commands::search_commits,
    crate::commands::blame_file,
    crate::commands::get_commit_count,
    crate::commands::get_file_history,
    crate::commands::get_file_diff_in_commit,
    // Merge commands
    crate::commands::merge_branch,
    crate::commands::merge_abort,
    crate::commands::merge_continue,
    // Rebase commands
    crate::commands::rebase_branch,
    crate::commands::rebase_onto,
    crate::commands::rebase_abort,
    crate::commands::rebase_continue,
    crate::commands::rebase_skip,
    crate::commands::get_rebase_preview,
    crate::commands::get_interactive_rebase_preview,
    crate::commands::interactive_rebase,
    crate::commands::get_rebase_progress,
    crate::commands::rebase_continue_with_message,
    // Cherry-pick commands
    crate::commands::cherry_pick,
    crate::commands::cherry_pick_abort,
    crate::commands::cherry_pick_continue,
    crate::commands::cherry_pick_skip,
    // Revert commands
    crate::commands::revert_commits,
    crate::commands::revert_abort,
    crate::commands::revert_continue,
    // Conflict resolution commands
    crate::commands::get_conflicted_files,
    crate::commands::get_conflict_content,
    crate::commands::resolve_conflict,
    crate::commands::mark_conflict_resolved,
    crate::commands::mark_conflict_unresolved,
    // Operation state
    crate::commands::get_operation_state,
    // Bisect commands
    crate::commands::bisect_start,
    crate::commands::bisect_mark,
    crate::commands::bisect_reset,
    crate::commands::bisect_state,
    crate::commands::bisect_log,
    // Reset commands
    crate::commands::reset_to_commit,
    // Stash commands
    crate::commands::stash_list,
    crate::commands::stash_save,
    crate::commands::stash_apply,
    crate::commands::stash_pop,
    crate::commands::stash_drop,
    crate::commands::stash_clear,
    crate::commands::stash_show,
    crate::commands::stash_branch,
    // Reflog commands
    crate::commands::reflog_list,
    crate::commands::reflog_refs,
    crate::commands::reflog_count,
    crate::commands::reflog_checkout,
    // Tag commands
    crate::commands::tag_list,
    crate::commands::tag_create,
    crate::commands::tag_delete,
    crate::commands::tag_push,
    crate::commands::tag_push_all,
    crate::commands::tag_delete_remote,
    // Submodule commands
    crate::commands::submodule_list,
    crate::commands::submodule_add,
    crate::commands::submodule_init,
    crate::commands::submodule_update,
    crate::commands::submodule_sync,
    crate::commands::submodule_deinit,
    crate::commands::submodule_remove,
    crate::commands::submodule_summary,
    // Worktree commands
    crate::commands::worktree_list,
    crate::commands::worktree_add,
    crate::commands::worktree_remove,
    crate::commands::worktree_lock,
    crate::commands::worktree_unlock,
    crate::commands::worktree_prune,
    // Git-flow commands
    crate::commands::gitflow_is_initialized,
    crate::commands::gitflow_config,
    crate::commands::gitflow_init,
    crate::commands::gitflow_feature_start,
    crate::commands::gitflow_feature_finish,
    crate::commands::gitflow_feature_publish,
    crate::commands::gitflow_feature_list,
    crate::commands::gitflow_release_start,
    crate::commands::gitflow_release_finish,
    crate::commands::gitflow_release_publish,
    crate::commands::gitflow_release_list,
    crate::commands::gitflow_hotfix_start,
    crate::commands::gitflow_hotfix_finish,
    crate::commands::gitflow_hotfix_publish,
    crate::commands::gitflow_hotfix_list,
    // Search commands
    crate::commands::grep_content,
    crate::commands::grep_commit,
    // Settings commands
    crate::commands::get_settings,
    crate::commands::save_settings,
    // Repository settings commands
    crate::commands::get_repository_settings,
    crate::commands::save_repository_user_config,
    crate::commands::save_repository_signing_config,
    // Hook commands
    crate::commands::list_hooks,
    crate::commands::get_hook,
    crate::commands::create_hook,
    crate::commands::update_hook,
    crate::commands::delete_hook,
    crate::commands::toggle_hook,
    crate::commands::get_hook_templates,
    crate::commands::get_hook_templates_for_type,
    // Signing commands
    crate::commands::get_signing_config,
    crate::commands::list_gpg_keys,
    crate::commands::list_ssh_keys,
    crate::commands::test_signing,
    crate::commands::is_signing_available,
    crate::commands::verify_commit_signature,
    // Archive & Patch commands
    crate::commands::create_archive,
    crate::commands::format_patch,
    crate::commands::create_patch,
    crate::commands::apply_patch,
    crate::commands::apply_mailbox,
    crate::commands::am_abort,
    crate::commands::am_continue,
    crate::commands::am_skip,
    // AI commands
    crate::commands::generate_commit_message,
    crate::commands::set_ai_api_key,
    crate::commands::has_ai_api_key,
    crate::commands::delete_ai_api_key,
    crate::commands::test_ai_connection,
    crate::commands::list_ai_models,
    crate::commands::generate_pr_description,
    // Gitignore commands
    crate::commands::add_to_gitignore,
    crate::commands::add_to_global_gitignore,
    crate::commands::get_ignore_options,
    // LFS commands
    crate::commands::lfs_check_installed,
    crate::commands::get_git_environment,
    crate::commands::lfs_status,
    crate::commands::lfs_install,
    crate::commands::lfs_track,
    crate::commands::lfs_untrack,
    crate::commands::lfs_list_patterns,
    crate::commands::lfs_list_files,
    crate::commands::lfs_fetch,
    crate::commands::lfs_pull,
    crate::commands::lfs_push,
    crate::commands::lfs_migrate,
    crate::commands::lfs_env,
    crate::commands::lfs_is_pointer,
    crate::commands::lfs_prune,
    // Integration commands
    crate::commands::integration_start_oauth,
    crate::commands::integration_cancel_oauth,
    crate::commands::integration_is_connected,
    crate::commands::integration_get_status,
    crate::commands::integration_disconnect,
    crate::commands::integration_detect_provider,
    crate::commands::integration_get_repo_info,
    crate::commands::integration_list_prs,
    crate::commands::integration_get_pr,
    crate::commands::integration_create_pr,
    crate::commands::integration_merge_pr,
    crate::commands::integration_list_issues,
    crate::commands::integration_get_issue,
    crate::commands::integration_create_issue,
    crate::commands::integration_list_labels,
    crate::commands::integration_list_ci_runs,
    crate::commands::integration_get_commit_status,
    crate::commands::integration_list_notifications,
    crate::commands::integration_mark_notification_read,
    crate::commands::integration_mark_all_notifications_read,
    crate::commands::integration_get_unread_count,
    // SSH Key Management commands
    crate::commands::list_ssh_keys_info,
    crate::commands::generate_ssh_key,
    crate::commands::get_ssh_public_key,
    crate::commands::get_ssh_key_fingerprint,
    crate::commands::delete_ssh_key,
    crate::commands::import_ssh_key,
    crate::commands::export_ssh_key,
    // Per-Remote SSH Key commands
    crate::commands::get_remote_ssh_key,
    crate::commands::set_remote_ssh_key,
    crate::commands::delete_remote_ssh_key,
    crate::commands::list_remote_ssh_keys,
    // SSH Key Format & Passphrase commands
    crate::commands::check_ssh_key_format,
    crate::commands::cache_ssh_passphrase,
    crate::commands::clear_ssh_passphrase,
    crate::commands::is_ssh_passphrase_cached,
    // Avatar commands
    crate::commands::get_avatar,
    crate::commands::clear_avatar_cache,
    crate::commands::get_avatar_data_url,
    // Custom actions commands
    crate::commands::list_global_actions,
    crate::commands::save_global_action,
    crate::commands::delete_global_action,
    crate::commands::list_repo_actions,
    crate::commands::save_repo_action,
    crate::commands::delete_repo_action,
    crate::commands::get_actions_for_context,
    crate::commands::get_all_actions,
    crate::commands::execute_custom_action,
];

/// Names of all commands the agent can run, sorted.
pub fn command_names() -> Vec<&'static str> {
    let mut names: Vec<_> = COMMANDS.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    names
}

/// Run `command` (the Tauri command name, e.g. `create_branch`) with camelCase `args`.
///
/// `null` args count as no args, like Tauri's `{}`.
/// Errors are serialized exactly as Tauri sends them to the frontend.
pub async fn dispatch(state: &AppState, command: &str, args: Value) -> Result<Value, Value> {
    log::debug!("Agent command: {command}");
    let Some((_, call)) = COMMANDS.iter().find(|(name, _)| *name == command) else {
        log::warn!("Unknown agent command: {command}");
        return Err(error_value(&AxisError::Other(format!(
            "Unknown command: {command}"
        ))));
    };
    let args = if args.is_null() { json!({}) } else { args };
    call(state, args).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::APP_ONLY_COMMANDS;
    use crate::host::RecordingHost;
    use crate::storage::Database;
    use tempfile::TempDir;

    async fn state_without_repo() -> (AppState, TempDir) {
        let db = Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);
        let data_dir = tempfile::tempdir().expect("should create app data dir");
        state.attach_host(RecordingHost::new(), data_dir.path().to_path_buf());
        (state, data_dir)
    }

    /// Repo with one commit and a repo-local identity (no global git config needed).
    fn init_repo() -> TempDir {
        let repo_dir = tempfile::tempdir().expect("should create repo dir");
        let repo = git2::Repository::init(repo_dir.path()).expect("should init repo");
        let mut config = repo.config().expect("should open repo config");
        config
            .set_str("user.name", "Test User")
            .expect("should set repo user.name");
        config
            .set_str("user.email", "test@example.com")
            .expect("should set repo user.email");
        let sig = repo.signature().expect("should read repo signature");
        let tree_id = repo
            .index()
            .expect("should open index")
            .write_tree()
            .expect("should write tree");
        let tree = repo.find_tree(tree_id).expect("should find tree");
        repo.commit(Some("HEAD"), &sig, &sig, "Initial commit", &tree, &[])
            .expect("should create initial commit");
        repo_dir
    }

    async fn state_with_repo() -> (AppState, TempDir, TempDir) {
        let (state, data_dir) = state_without_repo().await;
        let repo_dir = init_repo();
        let path = repo_dir
            .path()
            .canonicalize()
            .expect("should canonicalize repo path");
        state
            .switch_active_repository(&path)
            .await
            .expect("should open repo");
        (state, data_dir, repo_dir)
    }

    #[tokio::test]
    async fn dispatch_unknown_command_errors() {
        let (state, _data) = state_without_repo().await;
        let err = dispatch(&state, "nope", json!({}))
            .await
            .expect_err("unknown command should fail");
        assert_eq!(
            err,
            json!({ "type": "Other", "data": "Unknown command: nope" })
        );
    }

    #[tokio::test]
    async fn dispatch_without_repo_matches_tauri_error_shape() {
        let (state, _data) = state_without_repo().await;
        let err = dispatch(
            &state,
            "create_branch",
            json!({ "name": "a", "options": { "force": false } }),
        )
        .await
        .expect_err("no repo open should fail");
        assert_eq!(err, json!({ "type": "NoRepositoryOpen" }));
    }

    #[tokio::test]
    async fn dispatch_rename_branch_accepts_camel_case_and_missing_option() {
        let (state, _data, _repo) = state_with_repo().await;
        let created = dispatch(
            &state,
            "create_branch",
            json!({ "name": "a", "options": { "force": false } }),
        )
        .await
        .expect("create_branch should succeed");
        assert_eq!(created["name"], "a");
        let renamed = dispatch(
            &state,
            "rename_branch",
            json!({ "oldName": "a", "newName": "b" }),
        )
        .await
        .expect("rename_branch should succeed");
        assert_eq!(renamed["name"], "b");
    }

    #[tokio::test]
    async fn dispatch_rename_branch_accepts_explicit_null_option() {
        let (state, _data, _repo) = state_with_repo().await;
        dispatch(
            &state,
            "create_branch",
            json!({ "name": "a", "options": { "force": false } }),
        )
        .await
        .expect("create_branch should succeed");
        let renamed = dispatch(
            &state,
            "rename_branch",
            json!({ "oldName": "a", "newName": "b", "force": null }),
        )
        .await
        .expect("rename_branch with force: null should succeed");
        assert_eq!(renamed["name"], "b");
    }

    #[tokio::test]
    async fn dispatch_ignores_unknown_args() {
        let (state, _data, _repo) = state_with_repo().await;
        let created = dispatch(
            &state,
            "create_branch",
            json!({ "name": "a", "options": { "force": false }, "extra": 1 }),
        )
        .await
        .expect("unknown keys should be ignored like Tauri does");
        assert_eq!(created["name"], "a");
    }

    #[tokio::test]
    async fn dispatch_null_args_count_as_empty() {
        let (state, _data, _repo) = state_with_repo().await;
        let stashes = dispatch(&state, "stash_list", Value::Null)
            .await
            .expect("state-only command should accept null args");
        assert_eq!(stashes, json!([]));
    }

    #[tokio::test]
    async fn dispatch_bad_args_is_serialization_error() {
        let (state, _data, _repo) = state_with_repo().await;
        let err = dispatch(&state, "rename_branch", json!({ "oldName": 1 }))
            .await
            .expect_err("bad args should fail");
        assert_eq!(err["type"], "SerializationError");
    }

    #[test]
    fn agent_table_covers_every_bound_command() {
        let api = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../src/bindings/api.ts"
        ))
        .expect("should read api.ts");
        let re = regex::Regex::new(r#"TAURI_INVOKE\("([a-z0-9_]+)""#).expect("valid regex");
        let mut bound: Vec<&str> = re
            .captures_iter(&api)
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str())
            .filter(|name| !APP_ONLY_COMMANDS.contains(name))
            .collect();
        bound.sort_unstable();
        bound.dedup();
        assert_eq!(command_names(), bound);
    }

    #[tokio::test]
    async fn dispatch_stateless_command_needs_no_repo() {
        let (state, _data) = state_without_repo().await;
        let cached = dispatch(
            &state,
            "is_ssh_passphrase_cached",
            json!({ "keyPath": "/nope" }),
        )
        .await
        .expect("state-only command should run without a repo");
        assert_eq!(cached, json!(false));
        dispatch(&state, "lfs_check_installed", Value::Null)
            .await
            .expect("stateless command should run through the agent");
    }

    #[tokio::test]
    async fn dispatch_custom_actions_use_app_data_dir() {
        let (state, _data) = state_without_repo().await;
        let actions = dispatch(&state, "list_global_actions", Value::Null)
            .await
            .expect("global actions should read from the attached app data dir");
        assert_eq!(actions, json!([]));
    }

    #[tokio::test]
    async fn dispatch_open_url_goes_through_host() {
        let host = RecordingHost::new();
        let db = Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = AppState::new(db);
        let data_dir = tempfile::tempdir().expect("should create app data dir");
        state.attach_host(host.clone(), data_dir.path().to_path_buf());
        dispatch(&state, "open_url", json!({ "url": "https://example.com" }))
            .await
            .expect("open_url should succeed");
        assert_eq!(
            *host.opened_urls.lock(),
            vec!["https://example.com".to_string()]
        );
        let err = dispatch(&state, "open_url", json!({ "url": "file:///etc/passwd" }))
            .await
            .expect_err("non-web scheme should be rejected");
        assert_eq!(err["type"], "Other");
    }

    #[tokio::test]
    async fn dispatch_cancel_operation_returns_bool() {
        let (state, _data) = state_without_repo().await;
        let cancelled = dispatch(
            &state,
            "cancel_operation",
            json!({ "operationId": "missing" }),
        )
        .await
        .expect("cancel_operation should succeed");
        assert_eq!(cancelled, json!(false));
    }

    #[test]
    fn command_names_are_sorted_and_unique() {
        let names = command_names();
        assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
        assert!(names.contains(&"rename_branch"));
    }
}
