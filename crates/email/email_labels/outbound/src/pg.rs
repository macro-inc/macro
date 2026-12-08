//! The label ports on Postgres.

use crate::{delete, get, insert, pending_writes, thread_gain};
use email_labels_core::reads::{LabelReads, LabelledMessage, NewerLabelWrites};
use email_labels_core::state::{
    LabelCatalogQueries, LabelRestore, LabelWriteFacts, MessageLabelQueries, PendingLabelConfirm,
    PendingLabelMark, PendingLabelQueries, PendingLabelRestore,
};
use email_labels_core::statements::{CarriedLabel, LabelStatements};
use email_types::{db, service, service::label::Label};
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Label statements on the caller's connection or transaction.
pub struct PgLabelState<'a>(pub &'a mut PgConnection);

/// Label reads, catalog writes and pending-write marks, each on its own pooled
/// connection.
pub struct PgLabelCatalog<'a>(pub &'a PgPool);

impl PendingLabelQueries for PgLabelCatalog<'_> {
    type Err = sqlx::Error;
    async fn facts(
        &mut self,
        messages: &[Uuid],
        labels: &[String],
        write: Uuid,
    ) -> Result<Vec<LabelWriteFacts>, Self::Err> {
        pending_writes::label_write_facts(self.0, messages, labels, write).await
    }
}

impl PendingLabelRestore for PgLabelState<'_> {
    type Err = sqlx::Error;
    async fn remove(
        &mut self,
        messages: &[Uuid],
        write: Uuid,
    ) -> Result<Vec<LabelRestore>, Self::Err> {
        pending_writes::remove_pending_label_write(self.0, messages, write).await
    }
    async fn restore_present(
        &mut self,
        link: Uuid,
        messages: &[Uuid],
        labels: &[String],
    ) -> Result<(), Self::Err> {
        pending_writes::restore_present_labels(self.0, link, messages, labels).await
    }
    async fn restore_absent(
        &mut self,
        link: Uuid,
        messages: &[Uuid],
        labels: &[String],
    ) -> Result<(), Self::Err> {
        pending_writes::restore_absent_labels(self.0, link, messages, labels).await
    }
    async fn refresh_flags(&mut self, messages: &[Uuid]) -> Result<(), Self::Err> {
        pending_writes::refresh_restored_flags(self.0, messages).await
    }
}

impl PendingLabelMark for PgLabelState<'_> {
    type Err = sqlx::Error;
    async fn mark(
        &mut self,
        link: Uuid,
        messages: &[Uuid],
        label: &str,
        present: bool,
        write: Uuid,
    ) -> Result<(), Self::Err> {
        pending_writes::mark_pending_label_writes(
            &mut *self.0,
            link,
            messages,
            label,
            present,
            write,
        )
        .await
    }
}

impl PendingLabelMark for PgLabelCatalog<'_> {
    type Err = sqlx::Error;
    async fn mark(
        &mut self,
        link: Uuid,
        messages: &[Uuid],
        label: &str,
        present: bool,
        write: Uuid,
    ) -> Result<(), Self::Err> {
        pending_writes::mark_pending_label_writes(self.0, link, messages, label, present, write)
            .await
    }
}

impl PendingLabelConfirm for PgLabelState<'_> {
    type Err = sqlx::Error;
    async fn confirm(&mut self, messages: &[Uuid], write: Uuid) -> Result<(), Self::Err> {
        pending_writes::confirm_pending_label_writes(self.0, messages, write).await
    }
}

impl MessageLabelQueries for PgLabelState<'_> {
    async fn insert(
        &mut self,
        messages: &[Uuid],
        label: &str,
        link: Uuid,
    ) -> anyhow::Result<usize> {
        insert::insert_message_labels_batch(&mut *self.0, &messages.to_vec(), label, link).await
    }
    async fn delete(
        &mut self,
        messages: &[Uuid],
        label: &str,
        link: Uuid,
    ) -> anyhow::Result<usize> {
        delete::delete_message_labels_batch(&mut *self.0, &messages.to_vec(), label, link).await
    }
    async fn delete_labels(
        &mut self,
        message: Uuid,
        labels: &[String],
        link: Uuid,
    ) -> anyhow::Result<()> {
        delete::delete_db_message_labels(self.0, message, labels, link).await
    }
}

impl LabelCatalogQueries for PgLabelCatalog<'_> {
    async fn upsert(&mut self, labels: Vec<Label>) -> anyhow::Result<()> {
        insert::insert_or_update_labels(self.0, labels).await
    }
    async fn delete_relations(&mut self, link: Uuid, labels: Vec<String>) -> anyhow::Result<u64> {
        delete::delete_label_relations_by_provider_ids(self.0, link, labels).await
    }
    async fn delete_labels(&mut self, link: Uuid, labels: Vec<String>) -> anyhow::Result<u64> {
        delete::delete_labels_by_provider_ids(self.0, link, labels).await
    }
}

impl LabelStatements for PgLabelState<'_> {
    type Err = sqlx::Error;

    async fn lock_thread_label_writes(&mut self, thread_ids: &[Uuid]) -> Result<(), Self::Err> {
        pending_writes::lock_thread_label_writes(self.0, thread_ids).await
    }
    async fn absent_from_thread(
        &mut self,
        link_id: Uuid,
        thread_id: Uuid,
        provider_label_ids: &[String],
    ) -> Result<Vec<Uuid>, Self::Err> {
        thread_gain::absent_from_thread(self.0, link_id, thread_id, provider_label_ids).await
    }
    async fn carried_by_messages(
        &mut self,
        message_ids: &[Uuid],
        label_ids: &[Uuid],
    ) -> Result<Vec<CarriedLabel>, Self::Err> {
        thread_gain::carried_by_messages(self.0, message_ids, label_ids).await
    }
    async fn messages_changing_label(
        &mut self,
        link_id: Uuid,
        message_ids: &[Uuid],
        provider_label_id: &str,
        add: bool,
    ) -> Result<Vec<Uuid>, Self::Err> {
        get::messages_changing_label(&mut *self.0, link_id, message_ids, provider_label_id, add)
            .await
    }
    async fn pending_provider_label_ids(
        &mut self,
        message_id: Uuid,
    ) -> Result<Vec<String>, Self::Err> {
        pending_writes::pending_provider_label_ids(&mut *self.0, message_id).await
    }
    async fn stored_provider_label_ids(
        &mut self,
        message_id: Uuid,
    ) -> Result<Vec<String>, Self::Err> {
        get::stored_provider_label_ids(self.0, message_id).await
    }
    async fn insert_message_labels(
        &mut self,
        link_id: Uuid,
        message_id: Uuid,
        provider_label_ids: &[String],
        delete_old: bool,
        pending_provider_label_ids: &[String],
    ) -> anyhow::Result<()> {
        insert::insert_message_labels(
            self.0,
            link_id,
            message_id,
            provider_label_ids,
            delete_old,
            pending_provider_label_ids,
        )
        .await
    }
    async fn message_labels_in_bulk(
        &mut self,
        message_ids: &[Uuid],
    ) -> anyhow::Result<HashMap<Uuid, Vec<db::label::Label>>> {
        get::fetch_message_labels_in_bulk(&mut *self.0, message_ids).await
    }
}

impl LabelReads for PgLabelCatalog<'_> {
    type Err = sqlx::Error;

    async fn labels_by_link_id(&self, link_id: Uuid) -> anyhow::Result<Vec<service::label::Label>> {
        get::fetch_labels_by_link_id(self.0, link_id).await
    }
    async fn label_by_id(
        &self,
        label_id: Uuid,
        link_id: Uuid,
    ) -> anyhow::Result<Option<service::label::Label>> {
        get::fetch_label_by_id(self.0, label_id, link_id).await
    }
    async fn message_labels(&self, message_id: Uuid) -> anyhow::Result<Vec<db::label::Label>> {
        get::fetch_message_labels(self.0, message_id).await
    }
    async fn message_labels_in_bulk(
        &self,
        message_ids: &[Uuid],
    ) -> anyhow::Result<HashMap<Uuid, Vec<db::label::Label>>> {
        get::fetch_message_labels_in_bulk(self.0, message_ids).await
    }
    async fn labelled_messages_page(
        &self,
        link_id: Uuid,
        provider_label_id: &str,
        after: Uuid,
        limit: i64,
    ) -> anyhow::Result<Vec<LabelledMessage>> {
        get::fetch_labelled_messages_page(self.0, link_id, provider_label_id, after, limit).await
    }
    async fn new_to_thread(&self, message_id: Uuid) -> Result<Vec<Uuid>, Self::Err> {
        thread_gain::new_to_thread(self.0, message_id).await
    }
    async fn pending_provider_label_ids(&self, message_id: Uuid) -> Result<Vec<String>, Self::Err> {
        pending_writes::pending_provider_label_ids(self.0, message_id).await
    }
    async fn newer_label_writes(
        &self,
        message_ids: &[Uuid],
        provider_label_ids: &[String],
        write_id: Uuid,
    ) -> Result<Vec<NewerLabelWrites>, Self::Err> {
        pending_writes::newer_label_writes(self.0, message_ids, provider_label_ids, write_id).await
    }
}
