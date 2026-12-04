//! The Android app's backend: it forwards commands to `axis-agent` in Termux and relays its events.

pub mod handoff;
pub mod link;

use crate::agent::auth::Token;
use crate::agent::error_value;
use crate::agent::protocol::AgentMessage;
use crate::commands::validate_open_url;
use crate::error::{AxisError, Result};
use crate::host::HostHandle;
use handoff::Handoff;
use link::{Incoming, Link, Reply};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::{Invoke, InvokeBody, InvokeError};
use tauri::{Manager, Runtime, State};
#[cfg(mobile)]
use {crate::host::TauriHost, tauri::WindowEvent};

/// `/health` is on loopback, so a running agent answers at once.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);
const DISCONNECTED_EVENT: &str = "agent-disconnected";
const SETUP_REUSED_EVENT: &str = "agent-setup-reused";

/// The agent binary this app installs in Termux.
#[cfg(mobile)]
static AGENT: &[u8] = include_bytes!(env!(
    "AXIS_AGENT_PATH",
    "Set AXIS_AGENT_PATH to the axis-agent binary; scripts/build-android.sh does this"
));

/// What `agent_connect` found; anything but `Connected` needs the user in Termux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub enum AgentStatus {
    Connected,
    /// No agent answers and none was set up.
    NotSetUp,
    /// No agent answers, but one was set up before.
    NotRunning,
    /// The agent is another build than the one in this app.
    Outdated,
    /// The agent knows neither the setup token nor the stored one.
    Rejected,
}

/// What the setup dialog shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupScript {
    pub script: String,
    pub start_command: String,
}

/// A setup in progress: the candidate token, served until the agent proves it holds it.
struct Setup {
    token: String,
    _handoff: Handoff,
}

/// The link and the visibility the agent must know; one lock keeps them in step.
struct Current {
    link: Option<Arc<Link>>,
    foreground: bool,
}

pub struct Proxy {
    host: HostHandle,
    agent: &'static [u8],
    agent_hash: String,
    port: u16,
    token_path: PathBuf,
    current: Mutex<Current>,
    /// Serializes `connect`, so at most one link exists.
    connecting: tokio::sync::Mutex<()>,
    setup: Mutex<Option<Setup>>,
}

impl Proxy {
    pub fn new(
        host: HostHandle,
        agent: &'static [u8],
        port: u16,
        token_path: PathBuf,
    ) -> Arc<Self> {
        Arc::new(Self {
            host,
            agent,
            agent_hash: hex::encode(Sha256::digest(agent)),
            port,
            token_path,
            current: Mutex::new(Current {
                link: None,
                foreground: true,
            }),
            connecting: tokio::sync::Mutex::new(()),
            setup: Mutex::new(None),
        })
    }

    /// Connect to the agent unless a link is up: the setup token first, then the stored one.
    pub async fn connect(self: &Arc<Self>) -> AgentStatus {
        let _connecting = self.connecting.lock().await;
        if self.current.lock().link.is_some() {
            return AgentStatus::Connected;
        }
        let stored = self.stored_token();
        match self.health().await {
            None if stored.is_some() => return AgentStatus::NotRunning,
            None => return AgentStatus::NotSetUp,
            Some(hash) if hash != self.agent_hash => return AgentStatus::Outdated,
            Some(_) => {}
        }
        let candidate = self.setup.lock().as_ref().map(|setup| setup.token.clone());
        if let Some(candidate) = candidate {
            if self.try_token(&candidate).await {
                if let Err(e) = self.store_token(&candidate) {
                    log::error!(
                        "Cannot store the agent token; setup is needed again after a restart: {e}"
                    );
                }
                return AgentStatus::Connected;
            }
        }
        if let Some(stored) = stored {
            if self.try_token(&stored).await {
                return AgentStatus::Connected;
            }
        }
        AgentStatus::Rejected
    }

    /// Start a setup with a new candidate token, replacing any earlier setup.
    pub async fn setup(self: &Arc<Self>) -> Result<SetupScript> {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let proxy = Arc::downgrade(self);
        let candidate = token.clone();
        let on_reuse = move || {
            if let Some(proxy) = proxy.upgrade() {
                proxy.discard_setup(&candidate);
            }
        };
        let handoff = Handoff::start(self.agent, token.clone(), on_reuse).await?;
        let script = SetupScript {
            script: handoff.script(),
            start_command: handoff::start_command(),
        };
        *self.setup.lock() = Some(Setup {
            token,
            _handoff: handoff,
        });
        Ok(script)
    }

    /// Run `command` in the agent.
    pub async fn call(&self, command: &str, args: Value) -> Reply {
        let link = self.current.lock().link.clone();
        match link {
            Some(link) => link.call(command, args).await,
            None => Err(link::lost()),
        }
    }

    /// Remember whether the app is visible and tell the agent, so it can pause work.
    pub fn set_foreground(&self, foreground: bool) {
        let mut current = self.current.lock();
        current.foreground = foreground;
        if let Some(link) = &current.link {
            link.lifecycle(foreground);
        }
    }

    /// Handshake with `token`; on success the link becomes current and any setup ends.
    async fn try_token(self: &Arc<Self>, token: &str) -> bool {
        let token = match Token::parse(token) {
            Ok(token) => token,
            Err(e) => {
                log::error!("Ignoring an invalid agent token: {e}");
                return false;
            }
        };
        match link::connect(self.port, &token).await {
            Ok((link, incoming)) => {
                self.adopt(link, incoming);
                true
            }
            Err(e) => {
                log::info!("The agent refused a token: {e}");
                false
            }
        }
    }

    fn adopt(self: &Arc<Self>, link: Link, incoming: Incoming) {
        self.setup.lock().take();
        let link = Arc::new(link);
        {
            let mut current = self.current.lock();
            // The agent counts a new link as visible.
            if !current.foreground {
                link.lifecycle(false);
            }
            current.link = Some(Arc::clone(&link));
        }
        tokio::spawn(Arc::clone(self).relay(link, incoming));
    }

    async fn relay(self: Arc<Self>, link: Arc<Link>, mut incoming: Incoming) {
        while let Some(message) = incoming.recv().await {
            match message {
                AgentMessage::Event { name, payload } => self.host.emit_json(&name, payload),
                AgentMessage::OpenUrl { url } => {
                    if let Err(e) = validate_open_url(&url).and_then(|()| self.host.open_url(&url))
                    {
                        log::warn!("Did not open a URL for the agent: {e}");
                    }
                }
                AgentMessage::Reply { id, .. } => log::warn!("Ignoring reply {id} outside a call"),
            }
        }
        let mut current = self.current.lock();
        if current
            .link
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &link))
        {
            current.link = None;
            drop(current);
            log::warn!("Lost the link to the Axis agent");
            self.host.emit_json(DISCONNECTED_EVENT, Value::Null);
        }
    }

    /// The candidate was requested twice, so someone else may hold it: never adopt it.
    fn discard_setup(&self, candidate: &str) {
        let mut setup = self.setup.lock();
        if setup.as_ref().is_some_and(|setup| setup.token == candidate) {
            setup.take();
            drop(setup);
            self.host.emit_json(SETUP_REUSED_EVENT, Value::Null);
        }
    }

    /// The agent's build hash, or `None` if it does not answer.
    async fn health(&self) -> Option<String> {
        let url = format!("http://127.0.0.1:{}/health", self.port);
        let request = async {
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(HEALTH_TIMEOUT)
                .build()?;
            client
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await
        };
        match request.await {
            Ok(hash) => Some(hash),
            Err(e) => {
                log::info!("The Axis agent does not answer: {e}");
                None
            }
        }
    }

    fn stored_token(&self) -> Option<String> {
        match std::fs::read_to_string(&self.token_path) {
            Ok(token) => Some(token.trim().to_string()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                log::error!("Cannot read the stored agent token: {e}");
                None
            }
        }
    }

    fn store_token(&self, token: &str) -> std::io::Result<()> {
        if let Some(dir) = self.token_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.token_path, token)
    }
}

#[tauri::command]
async fn agent_connect(proxy: State<'_, Arc<Proxy>>) -> Result<AgentStatus> {
    Ok(proxy.connect().await)
}

#[tauri::command]
async fn agent_setup(proxy: State<'_, Arc<Proxy>>) -> Result<SetupScript> {
    proxy.setup().await
}

/// Answers `agent_connect` and `agent_setup`, and forwards every other command to the agent.
pub fn invoke_handler<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    let local = local_commands::<R>();
    move |invoke| match invoke.message.command() {
        "agent_connect" | "agent_setup" => local(invoke),
        _ => forward(invoke),
    }
}

/// The return type gives `generate_handler!`'s closure its argument type.
fn local_commands<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![agent_connect, agent_setup]
}

fn forward<R: Runtime>(invoke: Invoke<R>) -> bool {
    let command = invoke.message.command().to_string();
    let Some(proxy) = invoke
        .message
        .webview_ref()
        .try_state::<Arc<Proxy>>()
        .map(|proxy| Arc::clone(proxy.inner()))
    else {
        invoke.resolver.reject(error_value(&AxisError::Other(
            "The Axis agent proxy is not ready".to_string(),
        )));
        return true;
    };
    let InvokeBody::Json(args) = invoke.message.payload() else {
        invoke
            .resolver
            .reject(error_value(&AxisError::Other(format!(
                "{command} sent raw bytes, which the Axis agent does not take"
            ))));
        return true;
    };
    let args = args.clone();
    invoke.resolver.respond_async_serialized(async move {
        proxy.call(&command, args).await.map_err(InvokeError)
    });
    true
}

/// The Android app: a shell around the agent in Termux.
#[cfg(mobile)]
#[tauri::mobile_entry_point]
#[allow(clippy::large_stack_frames)] // tauri::generate_context!() creates large Context struct
pub fn run() {
    // shortcut: env_logger writes to stderr, which logcat does not show; add a logcat logger to debug on a device.
    env_logger::init();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notifications::init())
        .invoke_handler(invoke_handler())
        .setup(|app| {
            let token_path = app.path().app_data_dir()?.join("agent-token");
            let host = Arc::new(TauriHost(app.handle().clone()));
            app.manage(Proxy::new(host, AGENT, crate::agent::PORT, token_path));
            Ok(())
        })
        .on_window_event(|window, event| {
            let foreground = match event {
                WindowEvent::Suspended => false,
                WindowEvent::Resumed => true,
                _ => return,
            };
            if let Some(proxy) = window.try_state::<Arc<Proxy>>() {
                proxy.set_foreground(foreground);
            }
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        log::error!("Axis stopped: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::HeadChangedEvent;
    use crate::host::{self, Host, RecordingHost};
    use link::tests::{json, listen, start_agent, token, TestAgent, TOKEN_HEX};
    use serde_json::json;
    #[cfg(desktop)]
    use tauri::ipc::CallbackFn;
    #[cfg(desktop)]
    use tauri::webview::InvokeRequest;
    use tempfile::TempDir;

    const AGENT: &[u8] = b"agent build";

    fn agent_hash() -> String {
        hex::encode(Sha256::digest(AGENT))
    }

    fn new_proxy(port: u16, dir: &TempDir) -> (Arc<Proxy>, Arc<RecordingHost>) {
        let host = RecordingHost::new();
        let token_path = dir.path().join("data/agent-token");
        (Proxy::new(host.clone(), AGENT, port, token_path), host)
    }

    /// An agent that knows `token()`, and a proxy that has stored it.
    async fn agent_and_proxy() -> (TestAgent, Arc<Proxy>, Arc<RecordingHost>, TempDir) {
        let (listener, port) = listen().await;
        let agent = start_agent(listener, token(), &agent_hash()).await;
        let dir = tempfile::tempdir().expect("should create temp dir");
        let (proxy, host) = new_proxy(port, &dir);
        proxy
            .store_token(TOKEN_HEX)
            .expect("should store the token");
        (agent, proxy, host, dir)
    }

    async fn wait_until(cond: impl Fn() -> bool) -> bool {
        for _ in 0..250 {
            if cond() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[tokio::test]
    async fn reports_why_it_cannot_connect() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let free_port = listen().await.1;
        let (proxy, _host) = new_proxy(free_port, &dir);
        assert_eq!(proxy.connect().await, AgentStatus::NotSetUp);
        proxy
            .store_token(TOKEN_HEX)
            .expect("should store the token");
        assert_eq!(proxy.connect().await, AgentStatus::NotRunning);

        let (listener, port) = listen().await;
        let _outdated = start_agent(listener, token(), "another build").await;
        let (proxy, _host) = new_proxy(port, &dir);
        assert_eq!(proxy.connect().await, AgentStatus::Outdated);

        let (listener, port) = listen().await;
        let other = Token::parse(&"ab".repeat(32)).expect("valid token");
        let _stranger = start_agent(listener, other, &agent_hash()).await;
        let (proxy, _host) = new_proxy(port, &dir);
        assert_eq!(proxy.connect().await, AgentStatus::Rejected);
    }

    #[tokio::test]
    async fn adopts_the_setup_token_once_the_agent_proves_it_holds_it() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let (listener, port) = listen().await;
        let (proxy, _host) = new_proxy(port, &dir);
        let setup = proxy.setup().await.expect("should start a setup");
        assert_eq!(setup.start_command, handoff::start_command());
        let candidate = proxy.setup.lock().as_ref().expect("a setup").token.clone();
        let agent_token = Token::parse(&candidate).expect("valid token");
        let _agent = start_agent(listener, agent_token, &agent_hash()).await;

        assert_eq!(proxy.connect().await, AgentStatus::Connected);
        assert!(proxy.setup.lock().is_none());
        assert_eq!(proxy.stored_token(), Some(candidate));

        let link = proxy.current.lock().link.clone().expect("a link");
        assert_eq!(proxy.connect().await, AgentStatus::Connected);
        let same = proxy.current.lock().link.clone().expect("a link");
        assert!(Arc::ptr_eq(&link, &same));

        // After a restart the stored token connects.
        let (restarted, _host) = new_proxy(port, &dir);
        assert_eq!(restarted.connect().await, AgentStatus::Connected);
    }

    #[tokio::test]
    async fn relays_events_and_only_web_urls() {
        let (agent, proxy, host, _dir) = agent_and_proxy().await;
        assert_eq!(proxy.connect().await, AgentStatus::Connected);
        // A reply proves the agent has subscribed this link to events.
        json(proxy.call("get_settings", json!({})).await);

        host::emit(agent.host.as_ref(), &HeadChangedEvent);
        for url in ["file:///etc/passwd", "https://example.com"] {
            agent.host.open_url(url).expect("an app is connected");
        }
        assert!(wait_until(|| !host.opened_urls.lock().is_empty()).await);
        assert_eq!(*host.opened_urls.lock(), vec!["https://example.com"]);
        assert_eq!(host.names(), vec!["head-changed-event"]);
    }

    #[tokio::test]
    async fn tells_the_agent_at_once_when_it_connects_in_the_background() {
        let (agent, proxy, _host, _dir) = agent_and_proxy().await;
        proxy.set_foreground(false);
        assert_eq!(proxy.connect().await, AgentStatus::Connected);
        // Messages are handled in order, so a reply means the lifecycle took effect.
        json(proxy.call("get_settings", json!({})).await);
        assert!(!agent.state.is_background_fetch_running());

        proxy.set_foreground(true);
        json(proxy.call("get_settings", json!({})).await);
        assert!(agent.state.is_background_fetch_running());
    }

    #[test]
    fn a_dropped_link_emits_disconnected_and_fails_calls() {
        let agent_runtime = tokio::runtime::Runtime::new().expect("should build a runtime");
        let runtime = tokio::runtime::Runtime::new().expect("should build a runtime");
        let (agent, proxy, host, _dir) = agent_runtime.block_on(agent_and_proxy());
        runtime.block_on(async {
            assert_eq!(proxy.connect().await, AgentStatus::Connected);
            json(proxy.call("get_settings", json!({})).await);
        });

        // Stopping the agent's runtime closes its sockets.
        drop(agent);
        agent_runtime.shutdown_timeout(Duration::from_secs(5));
        runtime.block_on(async {
            assert!(wait_until(|| host.names() == [DISCONNECTED_EVENT]).await);
            assert!(proxy.current.lock().link.is_none());
            let err = proxy.call("get_settings", json!({})).await.err();
            assert_eq!(err, Some(link::lost()));
        });
    }

    #[tokio::test]
    async fn a_reused_setup_token_is_discarded() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let (proxy, host) = new_proxy(listen().await.1, &dir);
        let setup = proxy.setup().await.expect("should start a setup");
        let url = setup
            .script
            .split_whitespace()
            .find(|word| word.ends_with("/token"))
            .expect("the script fetches the token")
            .to_string();
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("should build a client");
        for status in [200, 410] {
            let response = client.get(&url).send().await.expect("should get");
            assert_eq!(response.status().as_u16(), status);
        }
        assert!(wait_until(|| host.names() == [SETUP_REUSED_EVENT]).await);
        assert!(proxy.setup.lock().is_none());
    }

    // Desktop only: `MockRuntime` cannot run on Android. `get_ipc_response` blocks its thread.
    #[cfg(desktop)]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_invoke_handler_forwards_commands_to_the_agent() {
        let (_agent, proxy, _host, _dir) = agent_and_proxy().await;
        let app = tauri::test::mock_builder()
            .invoke_handler(invoke_handler())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("should build the app");
        app.manage(proxy);
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .expect("should build the webview");
        let invoke = |cmd: &str, body: InvokeBody| {
            tauri::test::get_ipc_response(
                &webview,
                InvokeRequest {
                    cmd: cmd.into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    // The app's own origin, so app commands need no capability.
                    url: webview.url().expect("the webview has a URL"),
                    body,
                    headers: tauri::http::HeaderMap::default(),
                    invoke_key: tauri::test::INVOKE_KEY.to_string(),
                },
            )
        };

        assert_eq!(
            json(invoke("agent_connect", InvokeBody::default())),
            json!("Connected")
        );
        let settings = json(invoke("get_settings", json!({}).into()));
        assert!(settings.is_object(), "{settings}");
        let err = invoke("get_repository_info", json!({}).into()).err();
        assert_eq!(err, Some(json!({ "type": "NoRepositoryOpen" })));
        let raw = invoke("get_settings", InvokeBody::Raw(vec![1])).err();
        assert!(matches!(raw, Some(Value::Object(_))), "{raw:?}");
    }
}
