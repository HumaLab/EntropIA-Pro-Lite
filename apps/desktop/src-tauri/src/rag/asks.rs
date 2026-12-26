//! The chat questions in flight, so the person can stop waiting for one.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio_util::sync::CancellationToken;

/// What `rag_ask` answers when the person cancelled the question. The chat
/// recognises it (`RAG_CANCELLED` in `rag.ts`): it is not a failure to show.
pub(crate) const CANCELLED: &str = "rag_cancelled";

/// One cancellation token per question in flight, keyed by the id the chat
/// generated for it. Managed once in `lib.rs`.
#[derive(Clone, Default)]
pub(crate) struct RagAsks(Arc<Mutex<HashMap<String, CancellationToken>>>);

impl RagAsks {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers a question. Without an id (an old caller) it cannot be
    /// cancelled and runs as before.
    pub(crate) fn start(&self, request_id: Option<String>) -> Ask {
        let token = CancellationToken::new();
        if let Some(id) = &request_id {
            self.lock().insert(id.clone(), token.clone());
        }
        Ask {
            asks: self.clone(),
            request_id,
            token,
        }
    }

    /// Cancels a question. `false` when it already has its answer (or never
    /// existed): that answer is stored and on its way to the chat.
    pub(crate) fn cancel(&self, request_id: &str) -> bool {
        self.lock()
            .remove(request_id)
            .map(|token| token.cancel())
            .is_some()
    }
}

/// A question in flight. Dropping it forgets the registration.
pub(crate) struct Ask {
    asks: RagAsks,
    request_id: Option<String>,
    token: CancellationToken,
}

impl Ask {
    /// Runs the question until it answers or is cancelled. Cancelling drops
    /// the future, which closes a remote request at once, and tells a local
    /// generation to stop.
    pub(crate) async fn run<T>(
        &self,
        answer: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        tokio::select! {
            biased;
            () = self.token.cancelled() => Err(CANCELLED.to_string()),
            result = crate::llm::stop::scope(self.token.clone(), answer) => result,
        }
    }

    /// Closes the question to cancellation, right before its answer is
    /// stored: from here on it is either cancelled or saved, never both.
    pub(crate) fn settle(&self) -> Result<(), String> {
        match &self.request_id {
            Some(id) if self.asks.lock().remove(id).is_none() => Err(CANCELLED.to_string()),
            _ => Ok(()),
        }
    }
}

impl Drop for Ask {
    fn drop(&mut self) {
        if let Some(id) = &self.request_id {
            self.asks.lock().remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_ends_a_question_that_would_never_answer() {
        let asks = RagAsks::default();
        let ask = asks.start(Some("ask-1".into()));
        let waiting = ask.run(std::future::pending::<Result<(), String>>());
        let (result, cancelled) = tokio::join!(waiting, async { asks.cancel("ask-1") });
        assert!(cancelled);
        assert_eq!(result, Err(CANCELLED.to_string()));
    }

    #[tokio::test]
    async fn cancelling_leaves_the_other_questions_alone() {
        let asks = RagAsks::default();
        let first = asks.start(Some("ask-1".into()));
        let _second = asks.start(Some("ask-2".into()));
        assert!(asks.cancel("ask-2"));
        assert_eq!(first.run(async { Ok(7) }).await, Ok(7));
    }

    #[test]
    fn a_question_is_either_stored_or_cancelled() {
        let asks = RagAsks::default();
        let stored = asks.start(Some("ask-1".into()));
        assert_eq!(stored.settle(), Ok(()));
        assert!(!asks.cancel("ask-1"));

        let cancelled = asks.start(Some("ask-2".into()));
        assert!(asks.cancel("ask-2"));
        assert_eq!(cancelled.settle(), Err(CANCELLED.to_string()));
    }

    #[test]
    fn a_question_without_an_id_is_always_stored() {
        assert_eq!(RagAsks::default().start(None).settle(), Ok(()));
    }

    #[test]
    fn a_finished_question_is_forgotten() {
        let asks = RagAsks::default();
        drop(asks.start(Some("ask-1".into())));
        assert!(!asks.cancel("ask-1"));
    }
}
