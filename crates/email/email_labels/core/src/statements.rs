//! Label statements that run on a connection or transaction the caller owns.
//!
//! Code that stages, confirms or abandons a Gmail label write calls
//! [`LabelStatements::lock_thread_label_writes`] first, in the same
//! transaction. A write that reports which user labels a thread gains reads
//! [`LabelStatements::absent_from_thread`] before it changes labels and
//! [`LabelStatements::carried_by_messages`] after, under that lock (Outlook
//! writes hold the inbox row instead), so writes to a thread's messages take
//! turns and only the first one gains a label. Both read the effective labels,
//! which overlay Outlook category writes the provider has not confirmed yet.
//! Drafts are left out: a label waiting on a draft is not on the thread.

use email_types::db;
use std::collections::HashMap;
use uuid::Uuid;

/// A label one of the messages carries, and that message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedLabel {
    /// The label.
    pub label_id: Uuid,
    /// The first message of its thread carrying the label.
    pub message_id: Uuid,
    /// That message's thread.
    pub thread_id: Uuid,
}

/// Label statements on the caller's connection or transaction.
pub trait LabelStatements: Send {
    /// Original persistence failure, preserved for the transaction caller.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Make label writes that stage or undo a change on the same threads take
    /// turns until the transaction ends, so each reads the state the one
    /// before it left. Locks are taken in id order, so writers on several
    /// threads cannot deadlock each other.
    fn lock_thread_label_writes(
        &mut self,
        thread_ids: &[Uuid],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The link's user labels among `provider_label_ids` that no message of
    /// the thread carries. A thread that doesn't exist yet lacks them all.
    fn absent_from_thread(
        &mut self,
        link_id: Uuid,
        thread_id: Uuid,
        provider_label_ids: &[String],
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// Which of `label_ids` the messages carry, one row per thread and label:
    /// the first message carrying it.
    fn carried_by_messages(
        &mut self,
        message_ids: &[Uuid],
        label_ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<CarriedLabel>, Self::Err>> + Send;

    /// Messages among `message_ids` that gain `provider_label_id` when `add`
    /// is true, or lose it when false.
    fn messages_changing_label(
        &mut self,
        link_id: Uuid,
        message_ids: &[Uuid],
        provider_label_id: &str,
        add: bool,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// Provider label ids on the message with a local change Gmail has not
    /// confirmed yet.
    fn pending_provider_label_ids(
        &mut self,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Vec<String>, Self::Err>> + Send;

    /// Provider label ids stored on the message, without the effective-label
    /// overlay.
    fn stored_provider_label_ids(
        &mut self,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Vec<String>, Self::Err>> + Send;

    /// Put the message's labels in the catalog's `provider_label_ids`,
    /// skipping ids the catalog lacks. With `delete_old`, other labels are
    /// removed. Labels in `pending_provider_label_ids` keep their current
    /// state on the message.
    fn insert_message_labels(
        &mut self,
        link_id: Uuid,
        message_id: Uuid,
        provider_label_ids: &[String],
        delete_old: bool,
        pending_provider_label_ids: &[String],
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Each message's effective labels, keyed by message id.
    fn message_labels_in_bulk(
        &mut self,
        message_ids: &[Uuid],
    ) -> impl Future<Output = anyhow::Result<HashMap<Uuid, Vec<db::label::Label>>>> + Send;
}
