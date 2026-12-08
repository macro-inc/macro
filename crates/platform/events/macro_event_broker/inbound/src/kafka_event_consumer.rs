//! Kafka adapters for configuring topic-aware grouped and ungrouped consumers
//! and implementing the [`EventConsumer`] port.

use std::{marker::PhantomData, time::Duration};

use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, PartitionRange, Ungrouped};
use rdkafka::{
    TopicPartitionList,
    consumer::CommitMode,
    message::{BorrowedMessage, Message as _},
};

use crate::message::KafkaMessage;
use macro_event_broker_core::models::MessageWrapper;
use macro_event_broker_core::ports::EventConsumer;
use macro_event_broker_core::ports::MacroEventCollection;

/// Topic-aware wrapper around a [`KafkaEventConsumer`].
///
/// `T` selects grouped or [`Ungrouped`] consumption. `M` records the
/// [`MacroEventCollection`] whose topics were assigned or subscribed, so the
/// configured topic set remains visible in the adapter's type.
pub struct KafkaConsumerAdapter<T, M> {
    inner: KafkaEventConsumer<T>,
    topics: PhantomData<fn() -> M>,
}

impl<M: MacroEventCollection> KafkaConsumerAdapter<Ungrouped, M> {
    /// Creates an ungrouped adapter and manually assigns every topic in `M`.
    ///
    /// Every current partition starts at `initial_offset`. Topic metadata must
    /// be fetched within `metadata_timeout`; failures are returned to the
    /// caller.
    pub fn new_ungrouped(
        consumer: KafkaEventConsumer<Ungrouped>,
        initial_offset: InitialOffset,
        metadata_timeout: Duration,
    ) -> Result<Self, rootcause::Report> {
        consumer.assign_topics(M::topics(), initial_offset, metadata_timeout)?;
        Ok(KafkaConsumerAdapter {
            inner: consumer,
            topics: PhantomData,
        })
    }

    /// Creates an ungrouped adapter that receives every record published to the
    /// topics in `M` after this returns.
    ///
    /// All broker requests must finish within `timeout`; failures are returned
    /// to the caller.
    pub fn from_now(
        consumer: KafkaEventConsumer<Ungrouped>,
        timeout: Duration,
    ) -> Result<Self, rootcause::Report> {
        consumer.assign_topics_from_now(M::topics(), timeout)?;
        Ok(KafkaConsumerAdapter {
            inner: consumer,
            topics: PhantomData,
        })
    }

    /// Creates an ungrouped adapter that assigns `topics`, a subset of `M`'s,
    /// from each partition's first record published at or after `since_ms`
    /// (Unix milliseconds), and returns where each partition starts and ends;
    /// see [`KafkaEventConsumer::assign_topics_since`]. A topic of `M` left
    /// out is never fetched.
    pub fn since(
        consumer: KafkaEventConsumer<Ungrouped>,
        topics: &[&str],
        since_ms: i64,
        metadata_timeout: Duration,
    ) -> Result<(Self, Vec<PartitionRange>), rootcause::Report> {
        check_subset::<M>(topics)?;
        let ranges = consumer.assign_topics_since(topics, since_ms, metadata_timeout)?;
        Ok((
            KafkaConsumerAdapter {
                inner: consumer,
                topics: PhantomData,
            },
            ranges,
        ))
    }

    /// Creates an ungrouped adapter that assigns `topics`, a subset of `M`'s,
    /// at the offset `position` gives for each partition, or at its end; see
    /// [`KafkaEventConsumer::assign_topics_at`]. A topic of `M` left out is
    /// never fetched.
    pub fn at(
        consumer: KafkaEventConsumer<Ungrouped>,
        topics: &[&str],
        position: impl Fn(&str, i32) -> Option<i64>,
        metadata_timeout: Duration,
    ) -> Result<Self, rootcause::Report> {
        check_subset::<M>(topics)?;
        consumer.assign_topics_at(topics, position, metadata_timeout)?;
        Ok(KafkaConsumerAdapter {
            inner: consumer,
            topics: PhantomData,
        })
    }
}

/// Refuses topics outside `M`, whose records the adapter could not decode.
fn check_subset<M: MacroEventCollection>(topics: &[&str]) -> Result<(), rootcause::Report> {
    match topics.iter().find(|topic| !M::topics().contains(topic)) {
        Some(topic) => Err(rootcause::report!(
            "topic {topic} is not one of the collection's topics"
        )),
        None => Ok(()),
    }
}

impl<T: GroupName> KafkaConsumerAdapter<T, ()> {
    /// Wraps a grouped consumer before its event topics are subscribed.
    pub fn new(consumer: KafkaEventConsumer<T>) -> Self {
        KafkaConsumerAdapter {
            inner: consumer,
            topics: PhantomData,
        }
    }
}

impl<T: GroupName, M> KafkaConsumerAdapter<T, M> {
    /// Subscribes the grouped consumer to every topic declared by `M2`.
    ///
    /// Kafka subscription is synchronous, replaces the previous subscription,
    /// and causes the group coordinator to rebalance asynchronously while the
    /// consumer is polled. The returned adapter records `M2` in its type.
    pub fn subscribe<M2: MacroEventCollection>(
        self,
    ) -> Result<KafkaConsumerAdapter<T, M2>, rootcause::Report> {
        let KafkaConsumerAdapter { inner, .. } = self;
        inner.subscribe(M2::topics())?;
        Ok(KafkaConsumerAdapter {
            inner,
            topics: PhantomData,
        })
    }

    /// Commits a message using the caller-selected commit mode.
    pub fn commit_message(
        &self,
        message: &BorrowedMessage<'_>,
        mode: CommitMode,
    ) -> Result<(), rootcause::Report> {
        Ok(self.inner.commit_message(message, mode)?)
    }

    /// Commits each listed partition's offset, the next record the group reads.
    pub fn commit_offsets(
        &self,
        offsets: &TopicPartitionList,
        mode: CommitMode,
    ) -> Result<(), rootcause::Report> {
        Ok(self.inner.commit_offsets(offsets, mode)?)
    }

    /// The partitions currently assigned to this group member.
    pub fn assignment(&self) -> Result<TopicPartitionList, rootcause::Report> {
        Ok(self.inner.assignment()?)
    }

    /// Each assigned partition's next record to receive, from the client's
    /// state; see [`KafkaEventConsumer::position`].
    pub fn position(&self) -> Result<TopicPartitionList, rootcause::Report> {
        Ok(self.inner.position()?)
    }

    /// A partition's watermarks as of the client's last fetch from it; see
    /// [`KafkaEventConsumer::cached_watermarks`].
    pub fn cached_watermarks(
        &self,
        topic: &str,
        partition: i32,
    ) -> Result<(i64, i64), rootcause::Report> {
        Ok(self.inner.cached_watermarks(topic, partition)?)
    }
}

impl<T, M: MacroEventCollection> KafkaConsumerAdapter<T, M> {
    /// Pauses the partition containing `message`.
    ///
    /// Grouped consumers can use this to prevent a later cumulative commit
    /// from advancing past a failed record. Ungrouped consumers can use it to
    /// stop additional delivery from a failed partition.
    pub fn pause_message_partition(
        &self,
        message: &BorrowedMessage<'_>,
    ) -> Result<(), rootcause::Report> {
        Ok(self.inner.pause_message_partition(message)?)
    }
}

impl<T, M> EventConsumer<M> for KafkaConsumerAdapter<T, M>
where
    T: Send + Sync + 'static,
    M: MacroEventCollection + 'static,
{
    type MessageType<'a> = KafkaMessage<BorrowedMessage<'a>>;

    async fn recv<'a>(
        &'a self,
    ) -> Result<MessageWrapper<Self::MessageType<'a>, M>, rootcause::Report> {
        let message = self.inner.recv().await?;

        tracing::trace!(
            topic = message.topic(),
            partition = message.partition(),
            offset = message.offset(),
            payload_len = message.payload().map_or(0, <[u8]>::len),
            "received Kafka event message"
        );

        Ok(MessageWrapper::new(KafkaMessage::new(message)))
    }
}

#[cfg(test)]
mod test;
