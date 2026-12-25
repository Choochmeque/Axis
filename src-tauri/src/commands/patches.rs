use crate::error::Result;
use crate::models::{
    ApplyMailboxOptions, ApplyPatchOptions, ArchiveOptions, ArchiveResult, CreatePatchOptions,
    FormatPatchOptions, PatchResult,
};
use std::path::PathBuf;

// ==================== Archive Commands ====================

axis_command! {
    pub async fn create_archive(
        state,
        options: ArchiveOptions,
    ) -> Result<ArchiveResult> {
        let output_path = PathBuf::from(&options.output_path);
        state
            .get_git_service()?
            .read()
            .await
            .archive(
                &options.reference,
                &options.format,
                &output_path,
                options.prefix.as_deref(),
            )
            .await
    }
}

// ==================== Patch Commands ====================

axis_command! {
    /// Create patches from a commit range using git format-patch
    pub async fn format_patch(
        state,
        options: FormatPatchOptions,
    ) -> Result<PatchResult> {
        let output_dir = PathBuf::from(&options.output_dir);
        state
            .get_git_service()?
            .read()
            .await
            .format_patch(&options.range, &output_dir)
            .await
    }
}

axis_command! {
    /// Create a patch from a specific commit or staged changes
    pub async fn create_patch(
        state,
        options: CreatePatchOptions,
    ) -> Result<PatchResult> {
        let output_dir = PathBuf::from(&options.output_dir);

        // Generate output filename
        let filename = options.commit_oid.as_ref().map_or_else(
            || "staged-changes.patch".to_string(),
            |oid| format!("{}.patch", &oid[..7.min(oid.len())]),
        );

        let output_path = output_dir.join(filename);
        state
            .get_git_service()?
            .read()
            .await
            .create_patch_from_diff(options.commit_oid.as_deref(), &output_path)
            .await
    }
}

axis_command! {
    /// Apply a patch file (git apply)
    pub async fn apply_patch(
        state,
        options: ApplyPatchOptions,
    ) -> Result<PatchResult> {
        let patch_path = PathBuf::from(&options.patch_path);
        state
            .get_git_service()?
            .write()
            .await
            .apply_patch(&patch_path, options.check_only, options.three_way)
            .await
    }
}

axis_command! {
    /// Apply patches using git am (creates commits)
    pub async fn apply_mailbox(
        state,
        options: ApplyMailboxOptions,
    ) -> Result<PatchResult> {
        let patch_paths: Vec<PathBuf> = options.patch_paths.iter().map(PathBuf::from).collect();
        state
            .get_git_service()?
            .write()
            .await
            .apply_mailbox(&patch_paths, options.three_way)
            .await
    }
}

axis_command! {
    /// Abort an in-progress git am session
    pub async fn am_abort(state) -> Result<PatchResult> {
        state.get_git_service()?.write().await.am_abort().await
    }
}

axis_command! {
    /// Continue git am after resolving conflicts
    pub async fn am_continue(state) -> Result<PatchResult> {
        state.get_git_service()?.write().await.am_continue().await
    }
}

axis_command! {
    /// Skip the current patch in git am
    pub async fn am_skip(state) -> Result<PatchResult> {
        state.get_git_service()?.write().await.am_skip().await
    }
}
