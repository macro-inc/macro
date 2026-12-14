//! Label reads that run on their own pooled connection.

use email_types::{db, service};
use std::collections::HashMap;
use uuid::Uuid;

/// A message carrying a label, and its thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelledMessage {
    /// The message.
    pub message_id: Uuid,
    /// Its thread.
    pub thread_id: Uuid,
}

/// Live writes on one label that are newer than a write on the same messages.
#[derive(Debug, PartialEq, Eq)]
pub struct NewerLabelWrites {
    /// The label the newer writes change.
    pub provider_label_id: String,
    /// How many of the write's messages have one.
    pub messages: i64,
}

/// Label reads, each on its own connection.
pub trait LabelReads: Send + Sync {
    /// Original persistence failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The inbox's label catalog by name, without labels a queued mailbox
    /// settings change is deleting.
    fn labels_by_link_id(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<Vec<service::label::Label>>> + Send;

    /// One label of the inbox.
    fn label_by_id(
        &self,
        label_id: Uuid,
        link_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<Option<service::label::Label>>> + Send;

    /// The message's effective labels by name.
    fn message_labels(
        &self,
        message_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<Vec<db::label::Label>>> + Send;

    /// Each message's effective labels, keyed by message id.
    fn message_labels_in_bulk(
        &self,
        message_ids: &[Uuid],
    ) -> impl Future<Output = anyhow::Result<HashMap<Uuid, Vec<db::label::Label>>>> + Send;

    /// Up to `limit` messages of `link_id` carrying the provider label, in
    /// message id order after `after` (the nil id for the first page).
    fn labelled_messages_page(
        &self,
        link_id: Uuid,
        provider_label_id: &str,
        after: Uuid,
        limit: i64,
    ) -> impl Future<Output = anyhow::Result<Vec<LabelledMessage>>> + Send;

    /// The user labels a message carries that no earlier message of its
    /// thread does, for a thread imported whole: there is no state before the
    /// write to compare with. A later message counts as having arrived with
    /// its own labels; of two at the same time, the one with the lower id came
    /// first.
    fn new_to_thread(
        &self,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// Provider label ids on the message with a local change Gmail has not
    /// confirmed yet.
    fn pending_provider_label_ids(
        &self,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Vec<String>, Self::Err>> + Send;

    /// For each of `provider_label_ids`, how many of `message_ids` carry an
    /// unexpired write staged after `write_id`'s own row on that message.
    fn newer_label_writes(
        &self,
        message_ids: &[Uuid],
        provider_label_ids: &[String],
        write_id: Uuid,
    ) -> impl Future<Output = Result<Vec<NewerLabelWrites>, Self::Err>> + Send;
}
