//! `axis-agent`: serves the Axis backend to the Android app from inside Termux.

use std::process::ExitCode;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    match axis_lib::agent::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Axis agent failed: {e}");
            ExitCode::FAILURE
        }
    }
}
