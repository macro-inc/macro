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

    /// Creates an ungrouped adapter that assigns every topic in `M` from its
    /// first record published at or after `since_ms` (Unix milliseconds), and
    /// returns where each partition starts and ends; see
    /// [`KafkaEventConsumer::assign_topics_since`].
    pub fn since(
        consumer: KafkaEventConsumer<Ungrouped>,
        since_ms: i64,
        metadata_timeout: Duration,
    ) -> Result<(Self, Vec<PartitionRange>), rootcause::Report> {
        let ranges = consumer.assign_topics_since(M::topics(), since_ms, metadata_timeout)?;
        Ok((
            KafkaConsumerAdapter {
                inner: consumer,
                topics: PhantomData,
            },
            ranges,
        ))
    }

    /// Creates an ungrouped adapter that assigns every topic in `M` at the
    /// offset `position` gives for each partition, or at its end; see
    /// [`KafkaEventConsumer::assign_topics_at`].
    pub fn at(
        consumer: KafkaEventConsumer<Ungrouped>,
        position: impl Fn(&str, i32) -> Option<i64>,
        metadata_timeout: Duration,
    ) -> Result<Self, rootcause::Report> {
        consumer.assign_topics_at(M::topics(), position, metadata_timeout)?;
        Ok(KafkaConsumerAdapter {
            inner: consumer,
            topics: PhantomData,
        })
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

    /// Marks `message` handled; the client commits it about a second later,
    /// on revocation, or when the consumer is dropped. See
    /// [`KafkaEventConsumer::mark_handled`]. Returns whether the mark was
    /// stored.
    pub fn mark_handled(&self, message: &BorrowedMessage<'_>) -> bool {
        self.inner.mark_handled(message)
    }

    /// The partitions this member lost since the last call; see
    /// [`KafkaEventConsumer::take_revoked`].
    pub fn take_revoked(&self) -> Vec<(String, i32)> {
        self.inner.take_revoked()
    }

    /// Marks a partition's records before `next_offset` handled
    /// ([`KafkaEventConsumer::mark_position`]). Returns whether the mark was
    /// stored.
    pub fn mark_position(&self, topic: &str, partition: i32, next_offset: i64) -> bool {
        self.inner.mark_position(topic, partition, next_offset)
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
