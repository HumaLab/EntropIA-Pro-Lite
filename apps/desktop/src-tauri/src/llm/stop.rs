//! Lets a flow that was cancelled also stop the local generation it started.
//!
//! A cancelled async command drops its future, which closes a remote request
//! at once. The local engine runs on a blocking thread that nothing can drop:
//! it would keep the engine (and the CPU) busy for minutes after the person
//! gave up. So the flow runs inside [`scope`], its blocking work goes through
//! [`spawn_blocking`], and the engine asks [`requested`] between tokens.

use std::cell::RefCell;

use tokio_util::sync::CancellationToken;

/// The error of a generation that was told to stop.
#[cfg(feature = "local-ml")]
pub(crate) const STOPPED: &str = "generation_stopped";

tokio::task_local! {
    static FLOW: CancellationToken;
}

thread_local! {
    static WORKER: RefCell<Option<CancellationToken>> = const { RefCell::new(None) };
}

/// Runs `future` with `token` as the stop signal of its local generations.
pub(crate) async fn scope<F: std::future::Future>(
    token: CancellationToken,
    future: F,
) -> F::Output {
    FLOW.scope(token, future).await
}

/// `tokio::task::spawn_blocking` that hands the flow's stop signal over to the
/// blocking thread. Outside a [`scope`] it is the plain version.
#[cfg(any(feature = "local-ml", test))]
pub(crate) fn spawn_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> tokio::task::JoinHandle<T> {
    let token = FLOW.try_with(Clone::clone).ok();
    tokio::task::spawn_blocking(move || {
        // Blocking threads are reused: the signal must not outlive this work,
        // even when it panics.
        struct Clear;
        impl Drop for Clear {
            fn drop(&mut self) {
                WORKER.with(|worker| worker.replace(None));
            }
        }
        WORKER.with(|worker| worker.replace(token));
        let _clear = Clear;
        work()
    })
}

/// Whether the flow that started this thread's work was cancelled.
#[cfg(any(feature = "local-ml", test))]
pub(crate) fn requested() -> bool {
    WORKER.with(|worker| {
        worker
            .borrow()
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn blocking_work_sees_the_cancellation_of_its_flow() {
        let token = CancellationToken::new();
        let before = scope(token.clone(), async { spawn_blocking(requested).await }).await;
        assert!(!before.unwrap());

        token.cancel();
        let after = scope(token, async { spawn_blocking(requested).await }).await;
        assert!(after.unwrap());
    }

    #[test]
    fn a_reused_thread_keeps_no_signal_from_the_previous_work() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let token = CancellationToken::new();
            token.cancel();
            assert!(scope(token, async { spawn_blocking(requested).await })
                .await
                .unwrap());
            assert!(!spawn_blocking(requested).await.unwrap());
        });
    }
}
