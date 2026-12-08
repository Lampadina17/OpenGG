//! Device work off the window's threads.
//!
//! HID transfers block for a while and are async, so they run on a blocking thread with a tokio runtime of
//! their own: the window stays alive meanwhile, and no code blocks on a runtime from inside another one
//! (which panics).

use std::future::Future;

/// A current-thread runtime, for a thread that drives device calls by itself.
///
/// # Errors
///
/// When the runtime cannot start.
pub(crate) fn current_runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("the runtime could not start: {e}"))
}

/// Run `work` on a blocking thread with a runtime of its own, and wait for it without blocking the caller.
///
/// # Errors
///
/// The error of `work`, or a thread or runtime that failed.
pub(crate) async fn blocking<T, F, Fut>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, String>> + 'static,
{
    tokio::task::spawn_blocking(move || current_runtime()?.block_on(work()))
        .await
        .map_err(|error| format!("the device thread failed: {error}"))?
}

/// As [`blocking`], from a thread that may not await (such as the exit of the window): the work runs on a
/// thread of its own and this waits for it.
///
/// # Errors
///
/// As [`blocking`].
pub(crate) fn blocking_now<T, F, Fut>(work: F) -> Result<T, String>
where
    T: Send,
    F: FnOnce() -> Fut + Send,
    Fut: Future<Output = Result<T, String>>,
{
    std::thread::scope(|scope| {
        scope
            .spawn(move || current_runtime()?.block_on(work()))
            .join()
            .map_err(|_| "the device thread panicked".to_string())?
    })
}
