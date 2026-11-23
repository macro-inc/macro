//! Kafka record ownership at the domain port boundary.

use std::ops::Deref;

use macro_event_broker_core::ports::MessageParts;
use rdkafka::Message;

/// Owns a Kafka record while exposing its bytes to the broker's domain ports.
pub struct KafkaMessage<M>(M);

impl<M> KafkaMessage<M> {
    /// Wrap the original record without copying its payload or headers.
    pub fn new(message: M) -> Self {
        Self(message)
    }
}

impl<M> Deref for KafkaMessage<M> {
    type Target = M;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<M: Message> MessageParts for KafkaMessage<M> {
    fn key(&self) -> Option<&str> {
        self.0.key().and_then(|key| std::str::from_utf8(key).ok())
    }

    fn payload(&self) -> Option<&[u8]> {
        self.0.payload()
    }

    fn topic(&self) -> &str {
        self.0.topic()
    }
}

#[cfg(test)]
mod test;
