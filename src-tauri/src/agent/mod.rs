//! Tauri-free command dispatch for the remote agent: `{command, args}` JSON in, JSON out,
//! and the `axis-agent` startup that serves it from inside Termux.

pub mod auth;
#[cfg(any(target_os = "android", target_os = "linux"))]
pub mod ca_certs;
mod dispatch;
pub mod host;
pub mod lifecycle;
pub mod protocol;
pub mod server;

use crate::error::AxisError;
use crate::state::AppState;
use crate::storage::Database;
use auth::Token;
use host::AgentHost;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use server::Server;
use sha2::{Digest, Sha256};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::future::Future;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use tokio::net::TcpListener;

pub use dispatch::{command_names, dispatch};

/// The loopback port the Android app connects to.
pub const PORT: u16 = 47821;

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

/// `path` with `bin` in front, or `None` to leave `PATH` alone: `bin` is on it or cannot join it.
pub fn path_with_bin(path: Option<&OsStr>, bin: &Path) -> Option<OsString> {
    let mut dirs: Vec<PathBuf> = path
        .filter(|path| !path.is_empty())
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    if dirs.iter().any(|dir| dir == bin) {
        return None;
    }
    dirs.insert(0, bin.to_path_buf());
    match std::env::join_paths(dirs) {
        Ok(path) => Some(path),
        Err(e) => {
            log::error!("Cannot put {} on PATH: {e}", bin.display());
            None
        }
    }
}

/// Hex SHA-256 of the running binary; `/health` reports it so the app can spot a stale agent.
pub fn build_hash() -> crate::error::Result<String> {
    // Unlike `current_exe()`, this still reads the running binary after it is replaced on disk.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let exe = PathBuf::from("/proc/self/exe");
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let exe = std::env::current_exe()?;
    Ok(sha256_file(&exe)?)
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        match file.read(&mut chunk)? {
            0 => return Ok(hex::encode(hasher.finalize())),
            n => hasher.update(&chunk[..n]),
        }
    }
}

/// Bind the agent's loopback port and open its state in `data_dir`.
pub async fn start(
    data_dir: &Path,
    token: Token,
    build_hash: String,
    port: u16,
) -> crate::error::Result<(Arc<Server>, TcpListener)> {
    // Bind first, so a second agent fails before it opens the database.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|e| AxisError::Other(format!("Cannot listen on 127.0.0.1:{port}: {e}")))?;
    let state = Arc::new(AppState::new(Database::new(data_dir).await?));
    let host = Arc::new(AgentHost::new());
    state.attach_host(host.clone(), data_dir.to_path_buf());
    Ok((Server::new(state, host, token, build_hash), listener))
}

/// The token the app's setup wrote; the app must prove it knows the same one.
fn read_token(path: &Path) -> crate::error::Result<Token> {
    std::fs::read_to_string(path)
        .map_err(AxisError::from)
        .and_then(|text| Token::parse(&text))
        .map_err(|e| {
            AxisError::Other(format!(
                "Cannot use the agent token in {}: {e}. Set up the agent again from the Axis app.",
                path.display()
            ))
        })
}

/// Serve the backend on `127.0.0.1:PORT` until the process is killed.
pub fn run() -> crate::error::Result<()> {
    #[cfg(target_os = "android")]
    prepare_android();
    let data_dir = dirs::home_dir()
        .ok_or_else(|| AxisError::Other("Cannot find the home directory".to_string()))?
        .join(".axis-agent");
    let token = read_token(&data_dir.join("token"))?;
    let build_hash = build_hash()?;
    log::info!("Starting Axis agent {build_hash} on 127.0.0.1:{PORT}");
    tokio::runtime::Runtime::new()?.block_on(async {
        let (server, listener) = start(&data_dir, token, build_hash, PORT).await?;
        server.serve(listener).await;
        Ok(())
    })
}

/// Termux's tools on `PATH` and Android's CA certificates in libgit2.
#[cfg(target_os = "android")]
fn prepare_android() {
    let prefix =
        std::env::var_os("PREFIX").unwrap_or_else(|| "/data/data/com.termux/files/usr".into());
    let bin = Path::new(&prefix).join("bin");
    if let Some(path) = path_with_bin(std::env::var_os("PATH").as_deref(), &bin) {
        std::env::set_var("PATH", path);
    }
    ca_certs::register_system();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const TOKEN_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    fn join(dirs: &[&str]) -> OsString {
        std::env::join_paths(dirs).expect("should join paths")
    }

    #[test]
    fn into_reply_reports_unserializable_output() {
        // JSON object keys must be strings, so a byte-vector key cannot serialize.
        let output = BTreeMap::from([(vec![1_u8], 1)]);
        let err = into_reply(Ok(output)).expect_err("non-string map keys should fail");
        assert_eq!(err["type"], "SerializationError");
    }

    #[test]
    fn path_with_bin_prepends_bin_once() {
        let bin = Path::new("/prefix/bin");
        assert_eq!(path_with_bin(None, bin), Some(join(&["/prefix/bin"])));
        assert_eq!(
            path_with_bin(Some(OsStr::new("")), bin),
            Some(join(&["/prefix/bin"]))
        );
        assert_eq!(
            path_with_bin(Some(&join(&["/usr/bin", "/bin"])), bin),
            Some(join(&["/prefix/bin", "/usr/bin", "/bin"]))
        );
        assert_eq!(
            path_with_bin(Some(&join(&["/usr/bin", "/prefix/bin"])), bin),
            None
        );
        let unjoinable = if cfg!(windows) { "a\"b" } else { "a:b" };
        assert_eq!(path_with_bin(None, Path::new(unjoinable)), None);
    }

    #[test]
    fn sha256_file_hashes_in_chunks() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let path = dir.path().join("data");
        let data: Vec<u8> = (0..200_000_u32).map(|i| i.to_le_bytes()[0]).collect();
        std::fs::write(&path, &data).expect("should write data");
        assert_eq!(
            sha256_file(&path).expect("should hash"),
            hex::encode(Sha256::digest(&data))
        );
        assert!(sha256_file(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn build_hash_is_hex_sha256() {
        let hash = build_hash().expect("should hash the test binary");
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()), "{hash}");
    }

    #[test]
    fn read_token_points_to_setup_when_missing_or_bad() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let path = dir.path().join("token");
        let missing = read_token(&path).err();
        std::fs::write(&path, "not hex").expect("should write token");
        let bad = read_token(&path).err();
        for err in [missing, bad] {
            let err = err.expect("should fail").to_string();
            assert!(err.contains("Set up the agent again"), "{err}");
        }
        std::fs::write(&path, format!("{TOKEN_HEX}\n")).expect("should write token");
        assert!(read_token(&path).is_ok());
    }

    #[tokio::test]
    async fn start_serves_health_and_names_a_busy_port() {
        let data_dir = tempfile::tempdir().expect("should create temp dir");
        let token = Token::parse(TOKEN_HEX).expect("valid token");
        let (server, listener) = start(data_dir.path(), token.clone(), "hash".into(), 0)
            .await
            .expect("should start");
        let port = listener
            .local_addr()
            .expect("should have an address")
            .port();
        tokio::spawn(server.serve(listener));

        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("should build a client");
        let health = client
            .get(format!("http://127.0.0.1:{port}/health"))
            .send()
            .await
            .expect("should reach /health");
        assert_eq!(health.text().await.expect("should read body"), "hash");

        let busy = start(data_dir.path(), token, "hash".into(), port).await;
        let err = busy.err().expect("a busy port should fail").to_string();
        assert!(err.contains(&format!("127.0.0.1:{port}")), "{err}");
    }
}
