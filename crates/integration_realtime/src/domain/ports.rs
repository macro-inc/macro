//! What the fan-out reads from and what subscribers get.

use std::sync::Arc;

use futures::stream::BoxStream;
use integration_events::ConnectFinishedMetadata;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

/// Why a subscription stopped before its subscriber closed it: results
/// published after this point were not delivered, so the subscriber reads
/// the connection itself and subscribes again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConnectResultsMissed {
    /// The subscriber did not read its buffered results fast enough.
    #[error("connect results subscriber was too slow")]
    SlowConsumer,
    /// The subscriber fell behind the user's shared buffer.
    #[error("connect results subscriber fell behind and missed {skipped} results")]
    Lagged {
        /// Results the subscriber missed.
        skipped: u64,
    },
}

/// One user's connect results from now on. After an error the stream ends.
pub type ConnectResultStream =
    BoxStream<'static, Result<ConnectFinishedMetadata, ConnectResultsMissed>>;

/// Where finished connects arrive from.
pub trait ConnectResultSource: Send + Sync + 'static {
    /// Waits for the next finished connect. Cancel-safe.
    fn recv(&self) -> impl Future<Output = Result<ConnectFinishedMetadata, Report>> + Send;
}

/// User-scoped subscriptions to finished connects. Object safe, so request
/// data can hold it behind `Arc<dyn _>`.
pub trait ConnectResultSubscriptions: Send + Sync + 'static {
    /// The results of `user_id`'s connects that finish from now on.
    fn subscribe(&self, user_id: MacroUserIdStr<'static>) -> ConnectResultStream;
}

impl<S: ConnectResultSubscriptions> ConnectResultSubscriptions for Arc<S> {
    fn subscribe(&self, user_id: MacroUserIdStr<'static>) -> ConnectResultStream {
        self.as_ref().subscribe(user_id)
    }
}
