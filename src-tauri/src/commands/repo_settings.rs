use crate::error::Result;
use crate::models::{ListRemoteOptions, RepositorySettings, SigningFormat};

axis_command! {
    pub async fn get_repository_settings(state) -> Result<RepositorySettings> {
        let git_service = state.get_git_service()?;
        let guard = git_service.read().await;

        let (user_name, user_email) = guard.get_repo_user_config().await?;
        let (global_user_name, global_user_email) = guard.get_global_user_config().await?;
        let remotes = guard.list_remotes(ListRemoteOptions::default()).await?;
        let (signing_format, signing_key) = guard.get_repo_signing_config().await?;

        drop(guard);

        Ok(RepositorySettings {
            user_name,
            user_email,
            global_user_name,
            global_user_email,
            remotes,
            signing_format,
            signing_key,
        })
    }
}

axis_command! {
    pub async fn save_repository_user_config(
        state,
        user_name: Option<String>,
        user_email: Option<String>,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .set_repo_user_config(user_name.as_deref(), user_email.as_deref())
            .await
    }
}

axis_command! {
    pub async fn save_repository_signing_config(
        state,
        signing_format: Option<SigningFormat>,
        signing_key: Option<String>,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .set_repo_signing_config(signing_format.as_ref(), signing_key.as_deref())
            .await
    }
}
