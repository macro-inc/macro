use entity_kind::EntityType;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use thiserror::Error;
use utoipa::ToSchema;

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ToSchema)]
#[expect(
    missing_docs,
    reason = "Preserve the existing generated stream schema descriptions during the crate split."
)]
pub struct StreamId {
    pub entity_type: EntityType,
    pub entity_id: String,
    pub stream_id: String,
}

/// Result of an operation on the stream service.
pub type Result<T> = std::result::Result<T, StreamServiceError>;

/// Events published through the notification channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[non_exhaustive]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum StreamEvent {
    /// A new stream was created.
    Created(StreamId),
    /// A stream was closed.
    Closed(StreamId),
}

impl StreamEvent {
    /// Borrow the stream identified by this lifecycle event.
    pub fn id(&self) -> &StreamId {
        match self {
            Self::Created(id) => id,
            Self::Closed(id) => id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[expect(
    missing_docs,
    reason = "Preserve the existing generated stream schema descriptions during the crate split."
)]
pub struct StreamItem {
    pub id: StreamId,
    pub payload: serde_json::Value,
}

impl StreamItem {
    /// Attach a payload to its stream identity.
    pub fn new(id: StreamId, payload: serde_json::Value) -> Self {
        Self { id, payload }
    }
}

/// An adapter storage failure or a payload serialization failure.
#[derive(Debug, Error)]
pub enum StreamServiceError {
    /// The backing store could not complete an operation.
    #[error("storage error {0}")]
    StorageError(String),
    /// A stream payload could not be serialized or deserialized.
    #[error("serde error {0}")]
    SerdeError(serde_json::error::Error),
}

impl From<serde_json::error::Error> for StreamServiceError {
    fn from(value: serde_json::error::Error) -> Self {
        Self::SerdeError(value)
    }
}

impl std::fmt::Display for StreamId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}:{}",
            self.entity_type, self.entity_id, self.stream_id
        )
    }
}

impl TryFrom<String> for StreamId {
    type Error = StreamServiceError;
    fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
        let err = || StreamServiceError::StorageError("Invalid key.".into());
        let (entity_type_str, rest) = value.split_once(':').ok_or_else(err)?;
        let last_colon = rest.rfind(':').ok_or_else(err)?;
        let (entity_id, stream_id) = rest.split_at(last_colon);
        let stream_id = stream_id.trim_start_matches(':');
        let entity_type = EntityType::from_str(entity_type_str).map_err(|_| err())?;
        Ok(StreamId {
            entity_type,
            entity_id: entity_id.to_string(),
            stream_id: stream_id.to_string(),
        })
    }
}

#[cfg(test)]
mod test;
