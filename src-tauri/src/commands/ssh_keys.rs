use crate::error::Result;
use crate::models::{
    ExportSshKeyOptions, GenerateSshKeyOptions, ImportSshKeyOptions, RemoteSshKeyMapping,
    SshKeyFormat, SshKeyInfo,
};
use crate::services::SshKeyService;

// ==================== SSH Key Management (system-level) ====================

axis_command! {
    pub async fn list_ssh_keys_info(_state) -> Result<Vec<SshKeyInfo>> {
        SshKeyService::list_keys().await
    }
}

axis_command! {
    pub async fn generate_ssh_key(_state, options: GenerateSshKeyOptions) -> Result<SshKeyInfo> {
        SshKeyService::generate_key(options).await
    }
}

axis_command! {
    pub async fn get_ssh_public_key(_state, key_path: String) -> Result<String> {
        SshKeyService::get_public_key_content(&key_path)
    }
}

axis_command! {
    pub async fn get_ssh_key_fingerprint(_state, key_path: String) -> Result<String> {
        SshKeyService::get_fingerprint(&key_path).await
    }
}

axis_command! {
    pub async fn delete_ssh_key(_state, key_path: String) -> Result<()> {
        SshKeyService::delete_key(&key_path)
    }
}

axis_command! {
    pub async fn import_ssh_key(_state, options: ImportSshKeyOptions) -> Result<SshKeyInfo> {
        SshKeyService::import_key(options).await
    }
}

axis_command! {
    pub async fn export_ssh_key(_state, options: ExportSshKeyOptions) -> Result<()> {
        SshKeyService::export_key(&options)
    }
}

// ==================== Per-Remote SSH Key Mapping ====================

axis_command! {
    pub async fn get_remote_ssh_key(
        state,
        remote_name: String,
    ) -> Result<Option<String>> {
        let repo_path = state.get_repo_path_string()?;
        state
            .database()
            .get_remote_ssh_key(&repo_path, &remote_name)
            .await
    }
}

axis_command! {
    pub async fn set_remote_ssh_key(
        state,
        remote_name: String,
        ssh_key_path: String,
    ) -> Result<()> {
        let repo_path = state.get_repo_path_string()?;
        state
            .database()
            .set_remote_ssh_key(&repo_path, &remote_name, &ssh_key_path)
            .await
    }
}

axis_command! {
    pub async fn delete_remote_ssh_key(state, remote_name: String) -> Result<()> {
        let repo_path = state.get_repo_path_string()?;
        state
            .database()
            .delete_remote_ssh_key(&repo_path, &remote_name)
            .await
    }
}

axis_command! {
    pub async fn list_remote_ssh_keys(state) -> Result<Vec<RemoteSshKeyMapping>> {
        let repo_path = state.get_repo_path_string()?;
        let mappings = state.database().list_remote_ssh_keys(&repo_path).await?;
        Ok(mappings
            .into_iter()
            .map(|(remote_name, ssh_key_path)| RemoteSshKeyMapping {
                remote_name,
                ssh_key_path,
            })
            .collect())
    }
}

// ==================== SSH Key Format & Passphrase ====================

axis_command! {
    pub async fn check_ssh_key_format(_state, key_path: String) -> Result<SshKeyFormat> {
        SshKeyService::check_key_format(&key_path)
    }
}

axis_command! {
    pub async fn cache_ssh_passphrase(
        state,
        key_path: String,
        passphrase: String,
    ) -> Result<()> {
        state.cache_ssh_passphrase(&key_path, passphrase);
        Ok(())
    }
}

axis_command! {
    pub async fn clear_ssh_passphrase(state, key_path: String) -> Result<()> {
        state.clear_cached_ssh_passphrase(&key_path);
        Ok(())
    }
}

axis_command! {
    pub async fn is_ssh_passphrase_cached(
        state,
        key_path: String,
    ) -> Result<bool> {
        Ok(state.get_cached_ssh_passphrase(&key_path).is_some())
    }
}
