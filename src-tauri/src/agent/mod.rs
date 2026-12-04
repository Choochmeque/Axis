//! Tauri-free command dispatch for the remote agent: `{command, args}` JSON in, JSON out.

pub mod auth;
mod dispatch;
pub mod host;
pub mod lifecycle;
pub mod protocol;
pub mod server;

use crate::error::AxisError;
use crate::state::AppState;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

pub use dispatch::{command_names, dispatch};

/// Commands that only make sense inside the desktop app; they stay plain Tauri commands.
pub const APP_ONLY_COMMANDS: &[&str] = &[
    "show_in_folder",
    "open_terminal",
    "check_for_update",
    "download_and_install_update",
    "restart_app",
];

/// Reply of one command: the serialized output, or the error as Tauri sends it.
pub type CommandFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, Value>> + Send + 'a>>;

/// The agent entry point that `axis_command!` generates as `<command>::call`.
pub type CommandFn = for<'a> fn(&'a AppState, Value) -> CommandFuture<'a>;

/// Serialize an error exactly as Tauri serializes command errors for the frontend.
pub(crate) fn error_value(err: &AxisError) -> Value {
    serde_json::to_value(err).unwrap_or_else(|e| {
        log::error!("Failed to serialize error {err}: {e}");
        Value::String(err.to_string())
    })
}

pub(crate) fn parse_args<T: DeserializeOwned>(command: &str, args: Value) -> Result<T, Value> {
    serde_json::from_value(args).map_err(|e| {
        log::warn!("Invalid arguments for agent command {command}: {e}");
        error_value(&AxisError::SerializationError(e.to_string()))
    })
}

pub(crate) fn into_reply<T: Serialize>(result: crate::error::Result<T>) -> Result<Value, Value> {
    let output = result.map_err(|e| error_value(&e))?;
    serde_json::to_value(output).map_err(|e| {
        log::error!("Failed to serialize agent command output: {e}");
        error_value(&AxisError::from(e))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn into_reply_reports_unserializable_output() {
        // JSON object keys must be strings, so a byte-vector key cannot serialize.
        let output = BTreeMap::from([(vec![1_u8], 1)]);
        let err = into_reply(Ok(output)).expect_err("non-string map keys should fail");
        assert_eq!(err["type"], "SerializationError");
    }
}
