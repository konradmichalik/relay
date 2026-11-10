//! Ctrl+C during `relay run` (concept §8.2.1): the first stops the run after the current
//! request, the second ends the process at once. Both exit with 130.

use relay_core::runner::CancelToken;

/// Exit code for a run stopped by Ctrl+C.
pub const EXIT_INTERRUPTED: u8 = 130;

/// Runs `work` while listening for Ctrl+C on the current runtime.
pub async fn cancellable<T>(token: CancelToken, work: impl Future<Output = T>) -> T {
    let watcher = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
        token.cancel();
        eprintln!("relay: stopping after the current request; press Ctrl+C again to quit now");
        if tokio::signal::ctrl_c().await.is_ok() {
            std::process::exit(i32::from(EXIT_INTERRUPTED));
        }
    });
    let output = work.await;
    watcher.abort();
    output
}
