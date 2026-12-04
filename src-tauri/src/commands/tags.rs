use crate::error::Result;
use crate::models::{CreateTagOptions, ListTagsOptions, Tag, TagResult};

// ==================== Tag Commands ====================

axis_command! {
    /// List tags with optional filtering, sorting, and limiting
    pub async fn tag_list(
        state,
        options: Option<ListTagsOptions>,
    ) -> Result<Vec<Tag>> {
        state
            .get_git_service()?
            .read()
            .await
            .tag_list(options.unwrap_or_default())
            .await
    }
}

axis_command! {
    /// Create a new tag
    pub async fn tag_create(
        state,
        name: String,
        options: CreateTagOptions,
    ) -> Result<TagResult> {
        state
            .get_git_service()?
            .write()
            .await
            .tag_create(&name, &options)
            .await
    }
}

axis_command! {
    /// Delete a local tag
    pub async fn tag_delete(
        state,
        name: String,
    ) -> Result<TagResult> {
        state
            .get_git_service()?
            .write()
            .await
            .tag_delete(&name)
            .await
    }
}

axis_command! {
    /// Push a tag to a remote
    pub async fn tag_push(
        state,
        name: String,
        remote: String,
    ) -> Result<TagResult> {
        let ssh_creds = state.resolve_ssh_credentials(&remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .tag_push(&name, &remote, ssh_creds)
            .await
    }
}

axis_command! {
    /// Push all tags to a remote
    pub async fn tag_push_all(
        state,
        remote: String,
    ) -> Result<TagResult> {
        let ssh_creds = state.resolve_ssh_credentials(&remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .tag_push_all(&remote, ssh_creds)
            .await
    }
}

axis_command! {
    /// Delete a remote tag
    pub async fn tag_delete_remote(
        state,
        name: String,
        remote: String,
    ) -> Result<TagResult> {
        let ssh_creds = state.resolve_ssh_credentials(&remote).await?;
        state
            .get_git_service()?
            .write()
            .await
            .tag_delete_remote(&name, &remote, ssh_creds)
            .await
    }
}
