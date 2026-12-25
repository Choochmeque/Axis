use crate::error::Result;
use crate::models::{IgnoreOptions, IgnoreResult};

axis_command! {
    pub async fn add_to_gitignore(
        state,
        pattern: String,
        gitignore_path: String,
    ) -> Result<IgnoreResult> {
        state
            .get_git_service()?
            .write()
            .await
            .add_to_gitignore(&pattern, &gitignore_path)
            .await
    }
}

axis_command! {
    pub async fn add_to_global_gitignore(
        state,
        pattern: String,
    ) -> Result<IgnoreResult> {
        state
            .get_git_service()?
            .write()
            .await
            .add_to_global_gitignore(&pattern)
            .await
    }
}

axis_command! {
    pub async fn get_ignore_options(
        state,
        file_path: String,
    ) -> Result<IgnoreOptions> {
        state
            .get_git_service()?
            .read()
            .await
            .get_ignore_options(&file_path)
            .await
    }
}
