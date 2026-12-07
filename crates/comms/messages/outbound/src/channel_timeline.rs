//! Kafka transport for live channel timeline updates.

#[cfg(test)]
mod test;

use macro_event_broker_core::{EventBrokerError, MacroEvent as _, MacroEventBroker};
use macro_user_id::user_id::MacroUserIdStr;
pub use messages_core::events::{ChannelTimelineMacroEvent, ChannelTimelineTopicEvent};
use tracing::Instrument as _;

use messages_core::timeline_updates::{
    AddressedChannelTimelineUpdate, ChannelTimelineUpdatePublisher,
};

/// Largest encoded change a record carries. Kafka refuses records over
/// 1,000,000 bytes by default, which leaves room for [`MAX_AUDIENCE_BYTES`]
/// and the envelope.
const MAX_UPDATE_BYTES: usize = 512 * 1024;
/// Most encoded recipients a record carries. A topic limited below this refuses
/// a full audience even its hint.
const MAX_AUDIENCE_BYTES: usize = 256 * 1024;
/// Quotes and comma around an encoded recipient.
const RECIPIENT_OVERHEAD_BYTES: usize = 3;

/// Publishes live channel timeline updates through the event broker.
///
/// Records are sized for Kafka's default limit: a change too large for one is
/// published as the hint that it happened, and an audience too large for one is
/// split across several.
#[derive(Clone)]
pub struct BrokerChannelTimelinePublisher<Broker> {
    broker: Broker,
}

impl<Broker> BrokerChannelTimelinePublisher<Broker> {
    /// Publish through `broker`.
    pub fn new(broker: Broker) -> Self {
        Self { broker }
    }
}

impl<Broker: MacroEventBroker + Clone> BrokerChannelTimelinePublisher<Broker> {
    /// Schedule one record. One over the broker's size limit, such as for a
    /// topic set to smaller records than assumed here, is replaced by its hint;
    /// the broker logs every failed publish under the channel it is keyed by.
    fn send(&self, record: AddressedChannelTimelineUpdate) -> Result<(), EventBrokerError> {
        let seq = record.update.seq;
        // Made here, where the request's attribution still applies to it.
        let hint =
            (!record.update.truncated).then(|| ChannelTimelineMacroEvent::updated(record.hint()));
        let delivery = self
            .broker
            .send_event(&ChannelTimelineMacroEvent::updated(record))?;
        let Some(hint) = hint else {
            return Ok(());
        };
        let broker = self.broker.clone();
        tokio::spawn(
            async move {
                let Ok(Err(EventBrokerError::TooLarge(_))) = delivery.await else {
                    return;
                };
                tracing::warn!(
                    channel_id = hint.key(),
                    seq,
                    "channel timeline record is too large; its recipients catch up instead"
                );
                let _ = broker.send_event(&hint).inspect_err(|error| {
                    tracing::error!(error = ?error, seq, "failed to send channel timeline hint");
                });
            }
            .in_current_span(),
        );
        Ok(())
    }
}

/// Split recipients into runs that fit beside an update, in order.
fn audiences<'a>(
    recipients: &'a [MacroUserIdStr<'static>],
) -> impl Iterator<Item = &'a [MacroUserIdStr<'static>]> {
    let size = |id: &MacroUserIdStr| id.as_ref().len() + RECIPIENT_OVERHEAD_BYTES;
    let mut bytes = recipients.first().map_or(0, size);
    recipients.chunk_by(move |_, next| {
        let fits = bytes + size(next) <= MAX_AUDIENCE_BYTES;
        bytes = size(next) + if fits { bytes } else { 0 };
        fits
    })
}

impl<Broker: MacroEventBroker + Clone> ChannelTimelineUpdatePublisher
    for BrokerChannelTimelinePublisher<Broker>
{
    type Err = EventBrokerError;

    fn publish(&self, addressed: &AddressedChannelTimelineUpdate) -> Result<(), Self::Err> {
        let update = &addressed.update;
        let bytes = serde_json::to_vec(update)?.len();
        let update = if bytes > MAX_UPDATE_BYTES {
            tracing::warn!(
                channel_id = %update.channel_id,
                seq = update.seq,
                bytes,
                "channel timeline update is too large to carry; its recipients catch up instead"
            );
            update.hint()
        } else {
            update.clone()
        };

        // One refused run must not cost the others their update.
        let mut first_error = None;
        for recipients in audiences(&addressed.recipients) {
            let sent = self.send(AddressedChannelTimelineUpdate {
                recipients: recipients.to_vec(),
                update: update.clone(),
            });
            if let Err(error) = sent {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}
