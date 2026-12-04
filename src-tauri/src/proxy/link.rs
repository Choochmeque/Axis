//! The app's side of the agent wire protocol: one authenticated WebSocket for calls and events.

use crate::agent::auth::{self, Nonce, Role, Token, NONCE_LEN};
use crate::agent::error_value;
use crate::agent::protocol::{parse_blob_frame, AgentMessage, ClientMessage};
use crate::error::{AxisError, Result};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::InvokeResponseBody;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{client_async_with_config, WebSocketStream};

/// A call's result as Tauri hands it to the frontend: the output, or the error value.
pub type Reply = std::result::Result<InvokeResponseBody, Value>;

/// Events and URL requests from the agent; ends when the link closes.
pub type Incoming = mpsc::UnboundedReceiver<AgentMessage>;

/// Calls waiting for a reply; `None` once the link is closed.
type Pending = Mutex<Option<HashMap<u64, oneshot::Sender<Reply>>>>;

type Socket = WebSocketStream<TcpStream>;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
// shortcut: a blob travels as one in-memory message of up to 512 MiB; stream it if bigger files matter.
const MAX_MESSAGE: usize = 512 << 20;

/// An authenticated connection to the agent.
pub struct Link {
    outgoing: mpsc::UnboundedSender<Message>,
    pending: Arc<Pending>,
    next_id: AtomicU64,
}

/// Connect to the agent on `port` and prove that this app knows `token`.
pub async fn connect(port: u16, token: &Token) -> Result<(Link, Incoming)> {
    let socket = tokio::time::timeout(HANDSHAKE_TIMEOUT, handshake(port, token))
        .await
        .map_err(|_| AxisError::Other("The Axis agent did not answer in time".to_string()))??;
    let (sink, stream) = socket.split();
    let (outgoing, outgoing_rx) = mpsc::unbounded_channel();
    let (incoming_tx, incoming) = mpsc::unbounded_channel();
    let pending = Arc::new(Mutex::new(Some(HashMap::new())));
    tokio::spawn(write(sink, outgoing_rx));
    tokio::spawn(read(stream, Arc::clone(&pending), incoming_tx));
    let link = Link {
        outgoing,
        pending,
        next_id: AtomicU64::new(1),
    };
    Ok((link, incoming))
}

async fn handshake(port: u16, token: &Token) -> Result<Socket> {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let url = format!("ws://127.0.0.1:{port}/rpc");
    let (mut socket, _) = client_async_with_config(url, stream, Some(config))
        .await
        .map_err(socket_error)?;
    let nonce_app = auth::new_nonce();
    socket
        .send(Message::binary(nonce_app.to_vec()))
        .await
        .map_err(socket_error)?;
    let invalid = || AxisError::Other("The Axis agent sent an invalid handshake".to_string());
    let Some(Ok(Message::Binary(reply))) = socket.next().await else {
        return Err(invalid());
    };
    let (nonce_agent, proof) = reply.split_at_checked(NONCE_LEN).ok_or_else(invalid)?;
    let nonce_agent = Nonce::try_from(nonce_agent).map_err(|_| invalid())?;
    // Check the agent first: an impostor must not get this app's proof.
    if !token.verify(Role::Agent, &nonce_app, &nonce_agent, proof) {
        return Err(AxisError::Other(
            "The Axis agent does not know this app's token".to_string(),
        ));
    }
    let app_proof = token.proof(Role::App, &nonce_app, &nonce_agent);
    socket
        .send(Message::binary(app_proof.to_vec()))
        .await
        .map_err(socket_error)?;
    Ok(socket)
}

fn socket_error(e: impl std::fmt::Display) -> AxisError {
    AxisError::Other(format!("Cannot talk to the Axis agent: {e}"))
}

pub(crate) fn lost() -> Value {
    error_value(&AxisError::Other(
        "Lost the connection to the Axis agent in Termux".to_string(),
    ))
}

impl Link {
    /// Run `command` in the agent; its reply, or an error once the link is closed.
    pub async fn call(&self, command: &str, args: Value) -> Reply {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply_tx, reply_rx) = oneshot::channel();
        // Register before sending, so the reply cannot arrive first.
        let registered = self
            .pending
            .lock()
            .as_mut()
            .map(|calls| calls.insert(id, reply_tx));
        if registered.is_none() {
            return Err(lost());
        }
        let call = ClientMessage::Call {
            id,
            command: command.to_string(),
            args,
        };
        if !self.send(&call) {
            take_waiter(&self.pending, id);
            return Err(lost());
        }
        reply_rx.await.unwrap_or_else(|_| Err(lost()))
    }

    /// Tell the agent whether the app is visible, so it can pause work in the background.
    pub fn lifecycle(&self, foreground: bool) {
        if !self.send(&ClientMessage::Lifecycle { foreground }) {
            log::warn!("Cannot tell the closed agent link that foreground is {foreground}");
        }
    }

    fn send(&self, message: &ClientMessage) -> bool {
        match serde_json::to_string(message) {
            Ok(text) => self.outgoing.send(Message::text(text)).is_ok(),
            Err(e) => {
                log::error!("Cannot encode a message for the agent: {e}");
                false
            }
        }
    }
}

async fn write(
    mut sink: SplitSink<Socket, Message>,
    mut outgoing: mpsc::UnboundedReceiver<Message>,
) {
    while let Some(message) = outgoing.recv().await {
        if let Err(e) = sink.send(message).await {
            log::warn!("Cannot send to the Axis agent: {e}");
            return;
        }
    }
    // The link was dropped.
    if let Err(e) = sink.close().await {
        log::debug!("Failed to close the agent link: {e}");
    }
}

async fn read(
    mut stream: SplitStream<Socket>,
    pending: Arc<Pending>,
    incoming: mpsc::UnboundedSender<AgentMessage>,
) {
    while let Some(frame) = stream.next().await {
        match frame {
            Ok(Message::Text(text)) => match serde_json::from_str::<AgentMessage>(&text) {
                Ok(AgentMessage::Reply { id, result }) => {
                    let reply = result.map(|output| InvokeResponseBody::Json(output.to_string()));
                    resolve(&pending, id, reply);
                }
                Ok(message) => {
                    if incoming.send(message).is_err() {
                        log::debug!("Dropped an agent message: nobody listens");
                    }
                }
                Err(e) => log::warn!("Ignoring a malformed message from the agent: {e}"),
            },
            Ok(Message::Binary(frame)) => match parse_blob_frame(&frame) {
                Some((id, data)) => {
                    resolve(&pending, id, Ok(InvokeResponseBody::Raw(data.to_vec())));
                }
                None => log::warn!("Ignoring a binary frame without a call id from the agent"),
            },
            Ok(_) => {}
            Err(e) => {
                log::warn!("The agent link failed: {e}");
                break;
            }
        }
    }
    log::info!("The link to the Axis agent closed");
    // Fails every waiting call and makes later calls fail at once.
    pending.lock().take();
}

fn take_waiter(pending: &Pending, id: u64) -> Option<oneshot::Sender<Reply>> {
    pending.lock().as_mut().and_then(|calls| calls.remove(&id))
}

fn resolve(pending: &Pending, id: u64, reply: Reply) {
    match take_waiter(pending, id) {
        Some(waiter) => {
            if waiter.send(reply).is_err() {
                log::debug!("Call {id} was abandoned before the agent replied");
            }
        }
        None => log::warn!("The agent replied to unknown call {id}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::agent::host::AgentHost;
    use crate::agent::server::Server;
    use crate::events::HeadChangedEvent;
    use crate::host;
    use crate::state::AppState;
    use crate::storage::Database;
    use serde_json::json;
    use tempfile::TempDir;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    pub const TOKEN_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    pub fn token() -> Token {
        Token::parse(TOKEN_HEX).expect("valid token")
    }

    pub struct TestAgent {
        pub state: Arc<AppState>,
        pub host: Arc<AgentHost>,
        pub port: u16,
        _data_dir: TempDir,
    }

    /// A real agent serving on `listener` that knows `token` and reports `build_hash`.
    pub async fn start_agent(listener: TcpListener, token: Token, build_hash: &str) -> TestAgent {
        let db = Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = Arc::new(AppState::new(db));
        let host = Arc::new(AgentHost::new());
        let data_dir = tempfile::tempdir().expect("should create temp dir");
        state.attach_host(host.clone(), data_dir.path().to_path_buf());
        let port = listener
            .local_addr()
            .expect("should have an address")
            .port();
        let server = Server::new(
            Arc::clone(&state),
            Arc::clone(&host),
            token,
            build_hash.to_string(),
        );
        tokio::spawn(server.serve(listener));
        TestAgent {
            state,
            host,
            port,
            _data_dir: data_dir,
        }
    }

    /// Accept one app as an agent holding `agent_token`; the socket and the app's proof, if sent.
    async fn fake_agent(listener: TcpListener, agent_token: Token) -> (Socket, Option<Message>) {
        let (stream, _) = listener.accept().await.expect("should accept");
        let mut socket = accept_async(stream).await.expect("should upgrade");
        let Some(Ok(Message::Binary(nonce_app))) = socket.next().await else {
            panic!("expected the app's nonce");
        };
        let nonce_app = Nonce::try_from(&nonce_app[..]).expect("nonce length");
        let nonce_agent = auth::new_nonce();
        let proof = agent_token.proof(Role::Agent, &nonce_app, &nonce_agent);
        socket
            .send(Message::binary([nonce_agent, proof].concat()))
            .await
            .expect("should send proof");
        let app_proof = socket.next().await.and_then(std::result::Result::ok);
        (socket, app_proof)
    }

    pub async fn listen() -> (TcpListener, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("should bind");
        let port = listener
            .local_addr()
            .expect("should have an address")
            .port();
        (listener, port)
    }

    pub fn json(reply: Reply) -> Value {
        match reply {
            Ok(InvokeResponseBody::Json(text)) => {
                serde_json::from_str(&text).expect("should be JSON")
            }
            other => panic!("expected a JSON reply, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn calls_get_replies_and_errors_in_the_tauri_shape() {
        let agent = start_agent(listen().await.0, token(), "hash").await;
        let (link, _incoming) = connect(agent.port, &token()).await.expect("should connect");

        let settings = json(link.call("get_settings", Value::Null).await);
        assert!(settings.is_object(), "{settings}");
        let err = link
            .call("get_repository_info", Value::Null)
            .await
            .expect_err("no repository is open");
        assert_eq!(err, json!({ "type": "NoRepositoryOpen" }));
    }

    #[tokio::test]
    async fn an_agent_with_another_token_gets_no_proof() {
        let (listener, port) = listen().await;
        let other = Token::parse(&"ab".repeat(32)).expect("valid token");
        let agent = tokio::spawn(fake_agent(listener, other));

        let err = connect(port, &token()).await.err().expect("should refuse");
        assert!(err.to_string().contains("does not know"), "{err}");
        let (_socket, app_proof) = agent.await.expect("fake agent should finish");
        assert!(
            !matches!(app_proof, Some(Message::Binary(_))),
            "{app_proof:?}"
        );
    }

    #[tokio::test]
    async fn events_and_url_requests_arrive_as_incoming() {
        let agent = start_agent(listen().await.0, token(), "hash").await;
        let (link, mut incoming) = connect(agent.port, &token()).await.expect("should connect");
        // A reply proves the agent has subscribed this link to events.
        json(link.call("get_settings", Value::Null).await);

        host::emit(agent.host.as_ref(), &HeadChangedEvent);
        host::Host::open_url(agent.host.as_ref(), "https://example.com")
            .expect("an app is connected");
        assert_eq!(
            incoming.recv().await,
            Some(AgentMessage::Event {
                name: "head-changed-event".into(),
                payload: Value::Null,
            })
        );
        assert_eq!(
            incoming.recv().await,
            Some(AgentMessage::OpenUrl {
                url: "https://example.com".into(),
            })
        );
    }

    #[tokio::test]
    async fn blobs_above_the_default_frame_limit_arrive_whole() {
        let agent = start_agent(listen().await.0, token(), "hash").await;
        let repo = tempfile::tempdir().expect("should create temp dir");
        git2::Repository::init(repo.path()).expect("should init repo");
        let data: Vec<u8> = (0..17 << 20).map(|i: u32| i.to_le_bytes()[1]).collect();
        std::fs::write(repo.path().join("big.bin"), &data).expect("should write file");
        let repo_path = repo.path().canonicalize().expect("should canonicalize");
        agent
            .state
            .switch_active_repository(&repo_path)
            .await
            .expect("should open repo");
        let (link, _incoming) = connect(agent.port, &token()).await.expect("should connect");

        match link
            .call("get_file_blob", json!({ "path": "big.bin" }))
            .await
        {
            Ok(InvokeResponseBody::Raw(blob)) => assert!(blob == data, "blob differs"),
            other => panic!("expected raw bytes, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn a_closed_link_fails_waiting_and_later_calls() {
        let (listener, port) = listen().await;
        let agent = tokio::spawn(fake_agent(listener, token()));
        let (link, mut incoming) = connect(port, &token()).await.expect("should connect");
        let (mut socket, app_proof) = agent.await.expect("fake agent should finish");
        assert!(matches!(app_proof, Some(Message::Binary(_))));

        let link = Arc::new(link);
        let waiting = tokio::spawn({
            let link = Arc::clone(&link);
            async move { link.call("get_settings", Value::Null).await }
        });
        let Some(Ok(Message::Text(call))) = socket.next().await else {
            panic!("expected the call");
        };
        assert!(call.contains("get_settings"), "{call}");
        drop(socket);

        let err = waiting.await.expect("call task").expect_err("link closed");
        assert_eq!(err, lost());
        assert_eq!(incoming.recv().await, None);
        assert_eq!(
            link.call("get_settings", Value::Null).await.err(),
            Some(lost())
        );
        link.lifecycle(false);
    }
}
