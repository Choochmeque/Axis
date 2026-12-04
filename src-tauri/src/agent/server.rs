//! Loopback server: unauthenticated `GET /health` and the authenticated `GET /rpc` WebSocket.
//!
//! The wire protocol is in `docs/superpowers/plans/2026-12-04-android-agent-plan-2-agent-binary.md`.

use super::auth::{self, Nonce, Role, Token};
use super::host::AgentHost;
use super::lifecycle::Lifecycle;
use super::protocol::{blob_frame, AgentMessage, ClientMessage};
use super::{dispatch, error_value, parse_args};
use crate::commands::file_blob;
use crate::state::AppState;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use std::io::{Cursor, ErrorKind};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedReadHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{timeout_at, Instant};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{Bytes, Error as WsError, Message};
use tokio_tungstenite::WebSocketStream;

/// Longest HTTP request head read before routing.
const HEAD_LIMIT: u64 = 8 * 1024;
/// The request head, WebSocket upgrade and auth handshake must all finish within this.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlobArgs {
    path: String,
    commit_oid: Option<String>,
}

pub struct Server {
    state: Arc<AppState>,
    host: Arc<AgentHost>,
    lifecycle: Lifecycle,
    token: Token,
    build_hash: String,
}

impl Server {
    pub fn new(
        state: Arc<AppState>,
        host: Arc<AgentHost>,
        token: Token,
        build_hash: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            lifecycle: Lifecycle::new(Arc::clone(&state)),
            state,
            host,
            token,
            build_hash,
        })
    }

    /// Accept connections forever, one task each.
    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    tokio::spawn(Arc::clone(&self).handle(stream));
                }
                Err(e) => {
                    // Usually out of file descriptors; give open connections a moment to close.
                    log::error!("Failed to accept a connection: {e}");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                }
            }
        }
    }

    async fn handle(self: Arc<Self>, stream: TcpStream) {
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        let (read, mut write) = stream.into_split();
        let mut reader = BufReader::new(read);
        let head = match timeout_at(deadline, read_head(&mut reader)).await {
            Ok(Ok(head)) => head,
            Ok(Err(e)) => {
                log::debug!("Dropped a connection without a request head: {e}");
                return;
            }
            Err(_) => {
                log::debug!("Dropped a connection that sent no request head in time");
                return;
            }
        };

        let response = match get_path(&head) {
            Some("/rpc") => {
                // The WebSocket upgrade reads the request head again.
                let io = tokio::io::join(Cursor::new(head).chain(reader), write);
                self.rpc(io, deadline).await;
                return;
            }
            Some("/health") => format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                self.build_hash.len(),
                self.build_hash
            ),
            _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
        };
        if let Err(e) = write.write_all(response.as_bytes()).await {
            log::debug!("Failed to send an HTTP response: {e}");
        }
    }

    async fn rpc<S>(&self, io: S, deadline: Instant)
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let handshake = async {
            let mut ws = tokio_tungstenite::accept_async(io).await?;
            let trusted = self.authenticate(&mut ws).await?;
            Ok::<_, WsError>((ws, trusted))
        };
        let mut ws = match timeout_at(deadline, handshake).await {
            Ok(Ok((ws, true))) => ws,
            Ok(Ok((mut ws, false))) => {
                log::warn!("Rejected an app that failed authentication");
                let close = CloseFrame {
                    code: CloseCode::Policy,
                    reason: "authentication failed".into(),
                };
                if let Err(e) = ws.close(Some(close)).await {
                    log::debug!("Failed to close a rejected connection: {e}");
                }
                return;
            }
            Ok(Err(e)) => {
                log::warn!("Agent handshake failed: {e}");
                return;
            }
            Err(_) => {
                log::warn!("Agent handshake timed out");
                return;
            }
        };

        // Subscribe before resuming so this app also gets the reload events.
        let mut events = self.host.subscribe();
        let (replies, mut outgoing) = mpsc::unbounded_channel();
        let mut foreground = true;
        self.lifecycle.set(true).await;

        loop {
            let message = tokio::select! {
                frame = ws.next() => match frame {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str(&text) {
                            Ok(ClientMessage::Call { id, command, args }) => {
                                self.spawn_call(id, command, args, replies.clone());
                            }
                            Ok(ClientMessage::Lifecycle { foreground: now }) => {
                                if now != foreground {
                                    foreground = now;
                                    self.lifecycle.set(now).await;
                                }
                            }
                            Err(e) => log::warn!("Ignoring a malformed message from the app: {e}"),
                        }
                        continue;
                    }
                    // tungstenite answers pings and closes itself; after a close the stream ends.
                    Some(Ok(_)) => continue,
                    None => break,
                    Some(Err(e)) => {
                        log::warn!("App connection failed: {e}");
                        break;
                    }
                },
                Some(message) = outgoing.recv() => message,
                event = events.recv() => match event {
                    Ok(message) => match text_frame(&message) {
                        Some(message) => message,
                        None => continue,
                    },
                    Err(broadcast::error::RecvError::Lagged(missed)) => {
                        log::warn!("The app fell behind and missed {missed} events");
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
            };
            if let Err(e) = ws.send(message).await {
                log::warn!("Failed to send to the app: {e}");
                break;
            }
        }

        if foreground {
            self.lifecycle.set(false).await;
        }
    }

    /// Handshake steps 1–3; `Ok(false)` if the app sent a malformed nonce or a wrong proof.
    async fn authenticate<S>(&self, ws: &mut WebSocketStream<S>) -> Result<bool, WsError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let Some(nonce_app) = next_binary(ws)
            .await?
            .and_then(|data| Nonce::try_from(&data[..]).ok())
        else {
            return Ok(false);
        };
        let nonce_agent = auth::new_nonce();
        let proof = self.token.proof(Role::Agent, &nonce_app, &nonce_agent);
        ws.send(Message::binary([nonce_agent, proof].concat()))
            .await?;
        let proof = next_binary(ws).await?;
        Ok(proof.is_some_and(|proof| {
            self.token
                .verify(Role::App, &nonce_app, &nonce_agent, &proof)
        }))
    }

    /// Run one call in its own task; its reply goes back through `replies`.
    fn spawn_call(
        &self,
        id: u64,
        command: String,
        args: Value,
        replies: mpsc::UnboundedSender<Message>,
    ) {
        let state = Arc::clone(&self.state);
        tokio::spawn(async move {
            let message = if command == "get_file_blob" {
                match blob(&state, args).await {
                    Ok(data) => Some(Message::binary(blob_frame(id, &data))),
                    Err(error) => text_frame(&AgentMessage::Reply {
                        id,
                        result: Err(error),
                    }),
                }
            } else {
                let result = dispatch(&state, &command, args).await;
                text_frame(&AgentMessage::Reply { id, result })
            };
            if let Some(message) = message {
                if replies.send(message).is_err() {
                    log::debug!("The app disconnected before the reply to call {id}");
                }
            }
        });
    }
}

/// Read up to the blank line that ends an HTTP request head.
pub(crate) async fn read_head(reader: &mut BufReader<OwnedReadHalf>) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut limited = reader.take(HEAD_LIMIT);
    while !head.ends_with(b"\r\n\r\n") {
        if limited.read_until(b'\n', &mut head).await? == 0 {
            return Err(std::io::Error::new(
                ErrorKind::InvalidData,
                "request head is truncated or too long",
            ));
        }
    }
    Ok(head)
}

/// The path of a `GET` request line.
pub(crate) fn get_path(head: &[u8]) -> Option<&str> {
    let line = head.split(|&b| b == b'\r').next()?;
    let mut parts = std::str::from_utf8(line).ok()?.split(' ');
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(path)) => Some(path),
        _ => None,
    }
}

/// The next frame's bytes, or `None` if it is not a binary frame.
async fn next_binary<S>(ws: &mut WebSocketStream<S>) -> Result<Option<Bytes>, WsError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    match ws.next().await {
        Some(Ok(Message::Binary(data))) => Ok(Some(data)),
        Some(Ok(_)) | None => Ok(None),
        Some(Err(e)) => Err(e),
    }
}

/// `get_file_blob` returns raw bytes, so it bypasses JSON dispatch.
async fn blob(state: &AppState, args: Value) -> Result<Vec<u8>, Value> {
    let args: BlobArgs = parse_args("get_file_blob", args)?;
    file_blob(state, &args.path, args.commit_oid.as_deref())
        .await
        .map_err(|e| error_value(&e))
}

fn text_frame(message: &AgentMessage) -> Option<Message> {
    match serde_json::to_string(message) {
        Ok(text) => Some(Message::text(text)),
        Err(e) => {
            log::error!("Failed to serialize a message for the app: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::auth::NONCE_LEN;
    use crate::agent::protocol::parse_blob_frame;
    use crate::events::HeadChangedEvent;
    use crate::host::{self, Host};
    use crate::storage::Database;
    use serde_json::json;
    use std::net::SocketAddr;
    use tempfile::TempDir;
    use tokio_tungstenite::client_async;

    const TOKEN_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    type Client = WebSocketStream<TcpStream>;

    struct Agent {
        state: Arc<AppState>,
        host: Arc<AgentHost>,
        addr: SocketAddr,
        _data_dir: TempDir,
    }

    fn token() -> Token {
        Token::parse(TOKEN_HEX).expect("valid token")
    }

    async fn start_agent() -> Agent {
        let db = Database::open_in_memory()
            .await
            .expect("should create in-memory db");
        let state = Arc::new(AppState::new(db));
        let host = Arc::new(AgentHost::new());
        let data_dir = tempfile::tempdir().expect("should create temp dir");
        state.attach_host(host.clone(), data_dir.path().to_path_buf());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("should bind");
        let addr = listener.local_addr().expect("should have an address");
        let server = Server::new(
            Arc::clone(&state),
            Arc::clone(&host),
            token(),
            "build-hash".into(),
        );
        tokio::spawn(server.serve(listener));
        Agent {
            state,
            host,
            addr,
            _data_dir: data_dir,
        }
    }

    async fn http_get(addr: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(addr).await.expect("should connect");
        let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        stream
            .write_all(request.as_bytes())
            .await
            .expect("should send request");
        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .await
            .expect("should read response");
        response
    }

    async fn upgrade(addr: SocketAddr) -> Client {
        let stream = TcpStream::connect(addr).await.expect("should connect");
        client_async(format!("ws://{addr}/rpc"), stream)
            .await
            .expect("should upgrade")
            .0
    }

    /// Upgrade and authenticate as the app, proving `app_token`.
    async fn connect(addr: SocketAddr, app_token: &Token) -> Client {
        let mut ws = upgrade(addr).await;
        let nonce_app = auth::new_nonce();
        ws.send(Message::binary(nonce_app.to_vec()))
            .await
            .expect("should send nonce");
        let Message::Binary(reply) = next_message(&mut ws).await else {
            panic!("expected the agent's nonce and proof");
        };
        let (nonce_agent, proof) = reply.split_at(NONCE_LEN);
        let nonce_agent = Nonce::try_from(nonce_agent).expect("nonce length");
        assert!(token().verify(Role::Agent, &nonce_app, &nonce_agent, proof));
        let app_proof = app_token.proof(Role::App, &nonce_app, &nonce_agent);
        ws.send(Message::binary(app_proof.to_vec()))
            .await
            .expect("should send proof");
        ws
    }

    async fn next_message(ws: &mut Client) -> Message {
        tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("should get a message in time")
            .expect("connection should stay open")
            .expect("should read a message")
    }

    async fn send(ws: &mut Client, message: &ClientMessage) {
        let text = serde_json::to_string(message).expect("should serialize");
        ws.send(Message::text(text)).await.expect("should send");
    }

    /// Send a call and return its reply, skipping events that arrive meanwhile.
    async fn call(ws: &mut Client, id: u64, command: &str, args: Value) -> Message {
        let message = ClientMessage::Call {
            id,
            command: command.into(),
            args,
        };
        send(ws, &message).await;
        loop {
            let message = next_message(ws).await;
            let is_event = matches!(message, Message::Text(_))
                && matches!(parse(&message), AgentMessage::Event { .. });
            if !is_event {
                return message;
            }
        }
    }

    fn parse(message: &Message) -> AgentMessage {
        let Message::Text(text) = message else {
            panic!("expected a text frame, got {message:?}");
        };
        serde_json::from_str(text).expect("should be an agent message")
    }

    async fn wait_until(cond: impl Fn() -> bool) -> bool {
        for _ in 0..300 {
            if cond() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        cond()
    }

    #[tokio::test]
    async fn health_reports_the_build_and_other_paths_are_not_found() {
        let agent = start_agent().await;
        let health = http_get(agent.addr, "/health").await;
        assert!(health.starts_with("HTTP/1.1 200 OK\r\n"), "{health}");
        assert!(health.ends_with("\r\n\r\nbuild-hash"), "{health}");

        let missing = http_get(agent.addr, "/nope").await;
        assert!(
            missing.starts_with("HTTP/1.1 404 Not Found\r\n"),
            "{missing}"
        );

        // A connection that closes mid-head gets no reply.
        let mut stream = TcpStream::connect(agent.addr)
            .await
            .expect("should connect");
        stream
            .write_all(b"GET /health HTTP/1.1\r\n")
            .await
            .expect("should send");
        stream.shutdown().await.expect("should shut down");
        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .await
            .expect("should read");
        assert_eq!(response, b"");
    }

    #[test]
    fn get_path_reads_the_request_line() {
        assert_eq!(get_path(b"GET /rpc HTTP/1.1\r\n\r\n"), Some("/rpc"));
        assert_eq!(get_path(b"POST /rpc HTTP/1.1\r\n\r\n"), None);
        assert_eq!(get_path(b"GET\r\n\r\n"), None);
        assert_eq!(get_path(b"\xff /rpc\r\n\r\n"), None);
    }

    #[tokio::test]
    async fn authenticated_calls_get_replies_in_the_tauri_shape() {
        let agent = start_agent().await;
        let mut ws = connect(agent.addr, &token()).await;

        let ok = parse(&call(&mut ws, 1, "get_settings", Value::Null).await);
        assert!(
            matches!(
                ok,
                AgentMessage::Reply {
                    id: 1,
                    result: Ok(_)
                }
            ),
            "{ok:?}"
        );

        let err = parse(&call(&mut ws, 2, "get_repository_info", Value::Null).await);
        assert_eq!(
            err,
            AgentMessage::Reply {
                id: 2,
                result: Err(json!({ "type": "NoRepositoryOpen" })),
            }
        );
    }

    #[tokio::test]
    async fn unauthenticated_apps_are_closed_with_policy_violation() {
        let agent = start_agent().await;
        let other = Token::parse(&"ab".repeat(32)).expect("valid token");
        let mut wrong_proof = connect(agent.addr, &other).await;

        let mut no_nonce = upgrade(agent.addr).await;
        no_nonce
            .send(Message::text("hello"))
            .await
            .expect("should send");

        for ws in [&mut wrong_proof, &mut no_nonce] {
            match next_message(ws).await {
                Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
                other => panic!("expected a policy close, got {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn events_and_url_requests_reach_the_app() {
        let agent = start_agent().await;
        let mut ws = connect(agent.addr, &token()).await;
        // A reply proves the connection has subscribed to events.
        call(&mut ws, 1, "get_settings", Value::Null).await;

        host::emit(agent.host.as_ref(), &HeadChangedEvent);
        assert_eq!(
            parse(&next_message(&mut ws).await),
            AgentMessage::Event {
                name: "head-changed-event".into(),
                payload: Value::Null,
            }
        );

        agent
            .host
            .open_url("https://example.com")
            .expect("an app is connected");
        assert_eq!(
            parse(&next_message(&mut ws).await),
            AgentMessage::OpenUrl {
                url: "https://example.com".into(),
            }
        );
    }

    #[tokio::test]
    async fn file_blobs_arrive_as_binary_frames() {
        let agent = start_agent().await;
        let repo = tempfile::tempdir().expect("should create temp dir");
        git2::Repository::init(repo.path()).expect("should init repo");
        std::fs::write(repo.path().join("a.txt"), "hello").expect("should write file");
        let repo_path = repo.path().canonicalize().expect("should canonicalize");
        agent
            .state
            .switch_active_repository(&repo_path)
            .await
            .expect("should open repo");
        let mut ws = connect(agent.addr, &token()).await;
        // Connecting resumes work, which asks this app to reload the open repository.
        while !matches!(
            parse(&next_message(&mut ws).await),
            AgentMessage::Event { name, .. } if name == "head-changed-event"
        ) {}

        let frame = call(&mut ws, 9, "get_file_blob", json!({ "path": "a.txt" })).await;
        let Message::Binary(data) = frame else {
            panic!("expected a binary frame, got {frame:?}");
        };
        assert_eq!(parse_blob_frame(&data), Some((9, &b"hello"[..])));

        for (id, args) in [(10, json!({ "path": "missing.txt" })), (11, Value::Null)] {
            let reply = parse(&call(&mut ws, id, "get_file_blob", args).await);
            assert!(
                matches!(reply, AgentMessage::Reply { id: got, result: Err(_) } if got == id),
                "{reply:?}"
            );
        }
    }

    #[tokio::test]
    async fn lifecycle_messages_and_disconnects_pause_work() {
        let agent = start_agent().await;
        let mut ws = connect(agent.addr, &token()).await;
        // Messages are handled in order, so a reply means earlier ones took effect.
        call(&mut ws, 1, "get_settings", Value::Null).await;
        assert!(agent.state.is_background_fetch_running());

        // Already in the foreground: not counted twice.
        send(&mut ws, &ClientMessage::Lifecycle { foreground: true }).await;
        send(&mut ws, &ClientMessage::Lifecycle { foreground: false }).await;
        call(&mut ws, 2, "get_settings", Value::Null).await;
        assert!(!agent.state.is_background_fetch_running());

        ws.send(Message::text("not json"))
            .await
            .expect("should send");
        send(&mut ws, &ClientMessage::Lifecycle { foreground: true }).await;
        call(&mut ws, 3, "get_settings", Value::Null).await;
        assert!(agent.state.is_background_fetch_running());

        ws.close(None).await.expect("should close");
        let reply = next_message(&mut ws).await;
        assert!(matches!(reply, Message::Close(_)), "{reply:?}");
        assert!(
            wait_until(|| !agent.state.is_background_fetch_running()).await,
            "disconnecting the last app should pause work"
        );
    }
}
