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
    // Worktree commands
    crate::commands::worktree_list,
    crate::commands::worktree_add,
    crate::commands::worktree_remove,
    crate::commands::worktree_lock,
    crate::commands::worktree_unlock,
    crate::commands::worktree_prune,
    // Search commands
    crate::commands::grep_content,
    crate::commands::grep_commit,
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
    fn command_names_are_sorted_and_unique() {
        let names = command_names();
        assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
        assert!(names.contains(&"rename_branch"));
    }
}
