use crate::error::Result;
use crate::models::AppSettings;

axis_command! {
    pub async fn get_settings(state) -> Result<AppSettings> {
        state.get_settings().await
    }
}

axis_command! {
    pub async fn save_settings(state, settings: AppSettings) -> Result<()> {
        // Get old settings to check if auto_fetch_interval changed
        let old_interval = state
            .get_settings()
            .await
            .map(|s| s.auto_fetch_interval)
            .ok();

        // Save the new settings
        state.save_settings(&settings).await?;

        // Restart background fetch if interval changed
        if old_interval != Some(settings.auto_fetch_interval) {
            if let Err(e) = state.restart_background_fetch(settings.auto_fetch_interval) {
                log::warn!("Failed to restart background fetch: {e}");
            }
        }

        Ok(())
    }
}
