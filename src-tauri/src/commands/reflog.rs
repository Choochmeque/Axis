use crate::error::Result;
use crate::models::{ReflogEntry, ReflogOptions};

// ==================== Reflog Commands ====================

axis_command! {
    /// List reflog entries for a reference
    pub async fn reflog_list(
        state,
        options: ReflogOptions,
    ) -> Result<Vec<ReflogEntry>> {
        state
            .get_git_service()?
            .read()
            .await
            .get_reflog(&options)
            .await
    }
}

axis_command! {
    /// Get list of available reflogs (references that have reflog)
    pub async fn reflog_refs(state) -> Result<Vec<String>> {
        state.get_git_service()?.read().await.list_reflogs().await
    }
}

axis_command! {
    /// Get total count of reflog entries for a reference
    pub async fn reflog_count(
        state,
        refname: String,
    ) -> Result<usize> {
        state
            .get_git_service()?
            .read()
            .await
            .get_reflog_count(&refname)
            .await
    }
}

axis_command! {
    /// Checkout to a reflog entry (creates detached HEAD)
    pub async fn reflog_checkout(
        state,
        reflog_ref: String,
    ) -> Result<()> {
        state
            .get_git_service()?
            .write()
            .await
            .checkout_reflog_entry(&reflog_ref)
            .await
    }
}
