#![cfg(all(feature = "agent", unix))]

//! The `axis-agent` binary says what went wrong when it cannot start.
//! Unix only: `dirs::home_dir()` ignores `HOME` on Windows.

use axis_lib::agent::PORT;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

/// Runs the agent with `home` as its home directory; returns whether it succeeded, and its log.
fn run_agent(home: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_axis-agent"))
        .env("HOME", home)
        .output()
        .expect("should run axis-agent");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn agent_explains_a_missing_token_and_a_busy_port() {
    let home = tempfile::tempdir().expect("should create temp dir");
    let (ok, log) = run_agent(home.path());
    assert!(!ok);
    assert!(log.contains("Set up the agent again"), "{log}");

    let data_dir = home.path().join(".axis-agent");
    std::fs::create_dir(&data_dir).expect("should create the data dir");
    std::fs::write(
        data_dir.join("token"),
        "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    )
    .expect("should write the token");
    // Holding the port makes the agent fail instead of serving forever.
    let Ok(_port) = TcpListener::bind(("127.0.0.1", PORT)) else {
        eprintln!("Port {PORT} is busy; skipping the busy-port check");
        return;
    };
    let (ok, log) = run_agent(home.path());
    assert!(!ok);
    assert!(
        log.contains(&format!("Cannot listen on 127.0.0.1:{PORT}")),
        "{log}"
    );
}
