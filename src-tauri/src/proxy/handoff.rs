//! A loopback server that hands the setup script in Termux the agent binary and, once, a candidate token.

use crate::agent::server::{get_path, read_head};
use crate::agent::PORT;
use std::io;
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::{timeout_at, Instant};

/// Connections are served one at a time, so a stalled client may hold the server only this long.
const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Serves `/<code>/agent` and, once, `/<code>/token` on a random loopback port until dropped.
pub struct Handoff {
    port: u16,
    code: String,
    task: JoinHandle<()>,
}

/// What the handoff can still give out.
struct Files {
    prefix: String,
    agent: &'static [u8],
    token: Option<String>,
}

impl Drop for Handoff {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Handoff {
    /// Start serving; `on_reuse` runs when the token is requested again after it was served.
    pub async fn start(
        agent: &'static [u8],
        token: String,
        on_reuse: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let code = hex::encode(rand::random::<[u8; 16]>());
        let files = Files {
            prefix: format!("/{code}/"),
            agent,
            token: Some(token),
        };
        let task = tokio::spawn(serve(listener, files, on_reuse));
        Ok(Self { port, code, task })
    }

    /// The script the user pastes into Termux: it installs the agent and its token, then starts it.
    /// A failed step leaves the installed agent and token in place.
    pub fn script(&self) -> String {
        let url = format!("http://127.0.0.1:{}/{}", self.port, self.code);
        let start = start_command();
        format!(
            "sh -e <<'EOF'\n\
             command -v curl >/dev/null || pkg install -y curl </dev/null\n\
             cd ~\n\
             curl -fsS {url}/agent -o axis-agent.new\n\
             mkdir -p .axis-agent\n\
             (umask 077; curl -fsS {url}/token -o .axis-agent/token.new)\n\
             chmod +x axis-agent.new\n\
             pkill -x axis-agent && sleep 1 || true\n\
             mv -f axis-agent.new axis-agent\n\
             mv -f .axis-agent/token.new .axis-agent/token\n\
             grep -qsF '127.0.0.1:{PORT}/health' .bashrc || echo '{start}' >> .bashrc\n\
             {start}\n\
             EOF\n"
        )
    }
}

/// Starts the installed agent unless it already answers; `.bashrc` runs it in every new Termux session.
pub fn start_command() -> String {
    format!(
        "curl -fsS -m 2 http://127.0.0.1:{PORT}/health >/dev/null 2>&1 || (nohup ~/axis-agent >>~/.axis-agent/agent.log 2>&1 &)"
    )
}

async fn serve(listener: TcpListener, mut files: Files, on_reuse: impl Fn()) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                if answer(stream, &mut files).await {
                    log::warn!("The setup token was requested twice; discarding it");
                    on_reuse();
                }
            }
            Err(e) => {
                log::error!("Failed to accept a setup connection: {e}");
                tokio::time::sleep(ACCEPT_BACKOFF).await;
            }
        }
    }
}

/// Answer one request; returns whether it asked for the token after it was served.
async fn answer(stream: TcpStream, files: &mut Files) -> bool {
    let deadline = Instant::now() + EXCHANGE_TIMEOUT;
    let (read, mut write) = stream.into_split();
    let head = match timeout_at(deadline, read_head(&mut BufReader::new(read))).await {
        Ok(Ok(head)) => head,
        Ok(Err(e)) => {
            log::debug!("Dropped a setup connection without a request head: {e}");
            return false;
        }
        Err(_) => {
            log::debug!("Dropped a setup connection that sent no request head in time");
            return false;
        }
    };
    let token;
    let (status, body, reused): (&str, &[u8], bool) =
        match get_path(&head).and_then(|path| path.strip_prefix(files.prefix.as_str())) {
            Some("agent") => ("200 OK", files.agent, false),
            Some("token") => {
                token = files.token.take();
                token.as_ref().map_or(("410 Gone", b"", true), |token| {
                    ("200 OK", token.as_bytes(), false)
                })
            }
            _ => ("404 Not Found", b"", false),
        };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let response = async {
        write.write_all(head.as_bytes()).await?;
        write.write_all(body).await
    };
    match timeout_at(deadline, response).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::warn!("Failed to answer a setup request: {e}"),
        Err(_) => log::warn!("A setup request did not read its answer in time"),
    }
    reused
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::sync::mpsc;
    #[cfg(unix)]
    use {std::os::unix::fs::PermissionsExt, std::path::Path, std::process::Output};

    /// Records that it started, like a real agent would by listening.
    const AGENT: &[u8] = b"#!/bin/sh\necho started >> \"$HOME/started\"\n";
    const NEW_AGENT: &[u8] = b"#!/bin/sh\necho new >> \"$HOME/started\"\n";

    async fn start(agent: &'static [u8], token: &str) -> (Handoff, mpsc::UnboundedReceiver<()>) {
        let (reused_tx, reused) = mpsc::unbounded_channel();
        let handoff = Handoff::start(agent, token.to_string(), move || {
            reused_tx.send(()).expect("the test should listen");
        })
        .await
        .expect("should start the handoff");
        (handoff, reused)
    }

    /// The status line and body of `GET path`.
    async fn get(handoff: &Handoff, path: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, handoff.port))
            .await
            .expect("should connect");
        let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        stream
            .write_all(request.as_bytes())
            .await
            .expect("should send the request");
        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .await
            .expect("should read the response");
        let split = response
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("should have a head");
        let status = String::from_utf8_lossy(&response[..split])
            .lines()
            .next()
            .unwrap_or_default()
            .to_string();
        (status, response[split + 4..].to_vec())
    }

    #[tokio::test]
    async fn serves_the_agent_repeatedly_and_the_token_once() {
        let (handoff, mut reused) = start(AGENT, "candidate").await;
        let code = handoff.code.clone();
        assert_eq!(code.len(), 32);
        let ok = "HTTP/1.1 200 OK".to_string();

        for _ in 0..2 {
            assert_eq!(
                get(&handoff, &format!("/{code}/agent")).await,
                (ok.clone(), AGENT.to_vec())
            );
        }
        assert_eq!(
            get(&handoff, &format!("/{code}/token")).await,
            (ok, b"candidate".to_vec())
        );
        assert!(reused.try_recv().is_err());

        assert_eq!(
            get(&handoff, &format!("/{code}/token")).await,
            ("HTTP/1.1 410 Gone".to_string(), Vec::new())
        );
        tokio::time::timeout(Duration::from_secs(5), reused.recv())
            .await
            .expect("on_reuse should run")
            .expect("on_reuse should send");

        for path in ["/", "/agent", "/0123/agent", &format!("/{code}/agent/")] {
            assert_eq!(
                get(&handoff, path).await.0,
                "HTTP/1.1 404 Not Found",
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn dropping_the_handoff_stops_serving() {
        let (handoff, _reused) = start(AGENT, "candidate").await;
        let port = handoff.port;
        drop(handoff);
        let refused = async {
            while TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .is_ok()
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), refused)
            .await
            .expect("the port should close");
    }

    #[tokio::test]
    async fn the_script_only_carries_the_code() {
        let (handoff, _reused) = start(AGENT, "secret-candidate").await;
        let script = handoff.script();
        assert!(script.contains(&handoff.code));
        assert!(!script.contains("secret-candidate"));
        assert!(script.contains(&start_command()));
    }

    /// Runs `script` with `home` as `HOME` and the fake commands in `bin` first on `PATH`.
    #[cfg(unix)]
    async fn run(script: &str, home: &Path, bin: &Path) -> Output {
        let path = std::env::var("PATH").unwrap_or_default();
        tokio::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .env("HOME", home)
            .env("PATH", format!("{}:{path}", bin.display()))
            .output()
            .await
            .expect("should run sh")
    }

    #[cfg(unix)]
    async fn wait_for(path: &Path) -> bool {
        for _ in 0..250 {
            if path.exists() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_script_installs_and_starts_the_agent_and_keeps_it_on_reuse() {
        let home = tempfile::tempdir().expect("should create home");
        let bin = tempfile::tempdir().expect("should create bin");
        let pkill = bin.path().join("pkill");
        std::fs::write(
            &pkill,
            "#!/bin/sh\necho \"$@\" >> \"$HOME/pkill.log\"\nexit 1\n",
        )
        .expect("should write the fake pkill");
        std::fs::set_permissions(&pkill, std::fs::Permissions::from_mode(0o755))
            .expect("should make the fake pkill executable");
        let home = home.path();
        let token_path = home.join(".axis-agent/token");
        let guards = || {
            std::fs::read_to_string(home.join(".bashrc"))
                .expect("should read .bashrc")
                .matches(&start_command())
                .count()
        };

        let (first, _reused) = start(AGENT, "first-token").await;
        let output = run(&first.script(), home, bin.path()).await;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            std::fs::read(home.join("axis-agent")).expect("agent"),
            AGENT
        );
        assert_eq!(
            std::fs::read_to_string(&token_path).expect("token"),
            "first-token"
        );
        let mode = std::fs::metadata(&token_path)
            .expect("token")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(
            std::fs::read_to_string(home.join("pkill.log")).expect("pkill log"),
            "-x axis-agent\n"
        );
        assert!(
            wait_for(&home.join("started")).await,
            "the agent should start"
        );
        assert_eq!(guards(), 1);

        let (second, _reused) = start(AGENT, "second-token").await;
        let output = run(&second.script(), home, bin.path()).await;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            std::fs::read_to_string(&token_path).expect("token"),
            "second-token"
        );
        assert_eq!(guards(), 1);

        // Someone else took the token first: the script fails and the installed agent stays.
        let (third, mut reused) = start(NEW_AGENT, "third-token").await;
        get(&third, &format!("/{}/token", third.code)).await;
        let output = run(&third.script(), home, bin.path()).await;
        assert!(!output.status.success(), "{output:?}");
        tokio::time::timeout(Duration::from_secs(5), reused.recv())
            .await
            .expect("on_reuse should run")
            .expect("on_reuse should send");
        assert_eq!(
            std::fs::read(home.join("axis-agent")).expect("agent"),
            AGENT
        );
        assert_eq!(
            std::fs::read_to_string(&token_path).expect("token"),
            "second-token"
        );
    }
}
