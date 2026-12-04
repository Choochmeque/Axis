// Async runtime seam so services do not name `tauri::async_runtime` directly.
#[cfg(feature = "app")]
pub use tauri::async_runtime::{spawn, spawn_blocking, JoinHandle};
// shortcut: plain tokio needs an entered runtime (the one `agent::run` blocks on), unlike
// Tauri's global one; give the agent its own global runtime if it ever spawns from a bare thread.
#[cfg(not(feature = "app"))]
pub use tokio::{spawn, task::spawn_blocking, task::JoinHandle};

#[cfg(all(test, feature = "app"))]
mod tests {
    #[test]
    fn spawn_works_outside_tokio_context() {
        // Plain std thread with no runtime entered, mirroring Tauri's `.setup()`.
        let out = std::thread::spawn(|| crate::runtime::spawn(async { 7 }))
            .join()
            .expect("spawning thread should not panic");
        assert_eq!(
            tauri::async_runtime::block_on(out).expect("spawned task should complete"),
            7
        );
    }
}
