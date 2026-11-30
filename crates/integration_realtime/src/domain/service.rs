//! Fans finished connects out to their user's subscribers, mirroring the
//! realtime activity fan-out: one broadcast channel per subscribed user,
//! dropped when nobody listens.

#[cfg(test)]
mod test;

use std::{num::NonZeroUsize, time::Duration};

use broadcast::{BroadcastManager, ExitReason, GlobalSpawner};
use futures::StreamExt as _;
use integration_events::ConnectFinishedMetadata;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::prelude::{Report, ResultExt as _};
use tokio_retry::{Retry, strategy::ExponentialBackoff};

use super::ports::{
    ConnectResultSource, ConnectResultStream, ConnectResultSubscriptions, ConnectResultsMissed,
};

/// Results retained by each user's broadcast channel.
const BROADCAST_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(16).unwrap();
/// Results buffered for each individual subscriber.
const SUBSCRIBER_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(8).unwrap();
/// Total receive attempts before the fan-out returns for supervision.
const MAX_RECEIVE_ATTEMPTS: usize = 5;

/// Retries after one, two, four, and eight seconds.
fn receive_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take(MAX_RECEIVE_ATTEMPTS - 1)
}

/// Delivers each finished connect from `C` to its user's subscribers.
pub struct ConnectResultFanOut<C> {
    source: C,
    broadcasts: BroadcastManager<GlobalSpawner, MacroUserIdStr<'static>, ConnectFinishedMetadata>,
}

impl<C: ConnectResultSource> ConnectResultFanOut<C> {
    /// A fan-out over `source`; nothing is delivered until [`Self::run`].
    pub fn new(source: C) -> Self {
        Self {
            source,
            broadcasts: BroadcastManager::new(GlobalSpawner, BROADCAST_BUFFER_CAPACITY),
        }
    }

    /// Receives finished connects and delivers them until receiving fails
    /// [`MAX_RECEIVE_ATTEMPTS`] times in a row.
    ///
    /// Run it in a supervised task that restarts it. Results for users with
    /// no subscriber are dropped: nobody is waiting on them.
    pub async fn run(&self) -> Result<(), Report> {
        loop {
            let result = Retry::start(receive_retry_strategy(), || self.source.recv())
                .await
                .context(format!(
                    "failed to receive a connect result after {MAX_RECEIVE_ATTEMPTS} attempts"
                ))?;
            let user_id = result.user_id.clone();
            let _ = self.broadcasts.publish(&user_id, result);
        }
    }
}

impl<C: ConnectResultSource> ConnectResultSubscriptions for ConnectResultFanOut<C> {
    fn subscribe(&self, user_id: MacroUserIdStr<'static>) -> ConnectResultStream {
        let (receiver, exit_reason) = self
            .broadcasts
            .subscribe(user_id, SUBSCRIBER_BUFFER_CAPACITY)
            .into_parts();

        // Drain what was forwarded, then say whether results were missed:
        // a slow or lagging subscriber ends with an error so it resubscribes.
        futures::stream::unfold(Some((receiver, exit_reason)), |state| async move {
            let (mut receiver, exit_reason) = state?;
            if let Some(result) = receiver.recv().await {
                return Some((Ok(result), Some((receiver, exit_reason))));
            }

            let missed = match exit_reason.await {
                Ok(ExitReason::SlowConsumer) => ConnectResultsMissed::SlowConsumer,
                Ok(ExitReason::Lagging { skipped }) => ConnectResultsMissed::Lagged { skipped },
                Ok(ExitReason::ReceiverClosed | ExitReason::SenderClosed) | Err(_) => return None,
            };
            Some((Err(missed), None))
        })
        .boxed()
    }
}
