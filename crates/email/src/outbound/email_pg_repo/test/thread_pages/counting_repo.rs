//! An [`EmailRepo`] over Postgres that counts its calls, measures how many
//! run at once, and fails the ones a test picks.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::models::*;
use crate::domain::ports::{EmailRepo, LinkEmailSettings, RecipientsByMessageId};
use crate::outbound::email_pg_repo::EmailPgRepo;

pub(super) struct CountingRepo {
    inner: EmailPgRepo,
    calls: Mutex<HashMap<&'static str, usize>>,
    in_flight: AtomicUsize,
    most_in_flight: AtomicUsize,
    /// `thread_by_id` fails for this thread.
    pub(super) failing_thread: Option<Uuid>,
    /// `recipients_by_message_ids` fails whenever it is asked for this
    /// message, as for a row that fails to decode.
    pub(super) failing_message: Option<Uuid>,
}

impl CountingRepo {
    pub(super) fn new(inner: EmailPgRepo) -> Self {
        Self {
            inner,
            calls: Mutex::default(),
            in_flight: AtomicUsize::new(0),
            most_in_flight: AtomicUsize::new(0),
            failing_thread: None,
            failing_message: None,
        }
    }

    /// Calls per method since the last reset.
    pub(super) fn calls(&self, method: &str) -> usize {
        self.calls.lock().unwrap().get(method).copied().unwrap_or(0)
    }

    /// Calls to every method since the last reset.
    pub(super) fn total_calls(&self) -> usize {
        self.calls.lock().unwrap().values().sum()
    }

    /// The most calls that were running at once since the last reset.
    pub(super) fn most_in_flight(&self) -> usize {
        self.most_in_flight.load(Ordering::SeqCst)
    }

    pub(super) fn reset(&self) {
        self.calls.lock().unwrap().clear();
        self.most_in_flight.store(0, Ordering::SeqCst);
    }

    async fn track<Call: Future>(&self, method: &'static str, call: Call) -> Call::Output {
        *self.calls.lock().unwrap().entry(method).or_default() += 1;
        let running = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_in_flight.fetch_max(running, Ordering::SeqCst);
        let output = call.await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        output
    }
}

impl EmailRepo for CountingRepo {
    type Err = sqlx::Error;

    async fn thread_mailbox_operations(
        &self,
        link: Uuid,
        thread: Uuid,
    ) -> Result<Vec<crate::domain::models::mailbox_action::MailboxOperation>, Self::Err> {
        self.track(
            "thread_mailbox_operations",
            self.inner.thread_mailbox_operations(link, thread),
        )
        .await
    }

    async fn commit_sender_policy(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
        sender: &str,
        blocked: bool,
        important: Option<bool>,
    ) -> Result<(), EmailErr> {
        self.track(
            "commit_sender_policy",
            self.inner
                .commit_sender_policy(actor, link, sender, blocked, important),
        )
        .await
    }

    async fn commit_message_resolution(
        &self,
        actor: &MacroUserIdStr<'_>,
        plan: crate::domain::models::mailbox_operation::MessageResolutionPlan,
    ) -> Result<Uuid, EmailErr> {
        self.track(
            "commit_message_resolution",
            self.inner.commit_message_resolution(actor, plan),
        )
        .await
    }

    async fn message_operation_facts(
        &self,
        ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, crate::domain::models::mailbox_operation::MessageOperationFacts>,
        Self::Err,
    > {
        self.track(
            "message_operation_facts",
            self.inner.message_operation_facts(ids),
        )
        .await
    }

    async fn mailbox_action_messages(
        &self,
        link_id: Uuid,
        thread_id: Uuid,
    ) -> Result<Vec<crate::domain::models::mailbox_action::MailboxActionMessage>, Self::Err> {
        self.track(
            "mailbox_action_messages",
            self.inner.mailbox_action_messages(link_id, thread_id),
        )
        .await
    }

    async fn enqueue_mailbox_action(
        &self,
        link_id: Uuid,
        actor: MacroUserIdStr<'_>,
        action: &crate::domain::models::mailbox_action::MailboxAction,
        targets: &[crate::domain::models::mailbox_action::MailboxActionTarget],
    ) -> Result<Uuid, EmailErr> {
        self.track(
            "enqueue_mailbox_action",
            self.inner
                .enqueue_mailbox_action(link_id, actor, action, targets),
        )
        .await
    }

    async fn previews_for_view_cursor(
        &self,
        query: PreviewCursorQuery,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<EmailThreadPreview>, EmailErr> {
        self.track(
            "previews_for_view_cursor",
            self.inner.previews_for_view_cursor(query, user_id),
        )
        .await
    }

    async fn previews_page_for_view_cursor(
        &self,
        query: PreviewCursorQuery,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<crate::domain::models::PreviewCursorPage, EmailErr> {
        self.track(
            "previews_page_for_view_cursor",
            self.inner.previews_page_for_view_cursor(query, user_id),
        )
        .await
    }

    async fn attachments_by_thread_ids(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<Attachment>, Self::Err> {
        self.track(
            "attachments_by_thread_ids",
            self.inner.attachments_by_thread_ids(thread_ids),
        )
        .await
    }

    async fn contacts_by_thread_ids(&self, thread_ids: &[Uuid]) -> Result<Vec<Contact>, Self::Err> {
        self.track(
            "contacts_by_thread_ids",
            self.inner.contacts_by_thread_ids(thread_ids),
        )
        .await
    }

    async fn labels_by_thread_ids(
        &self,
        thread_ids: &[Uuid],
        reader: Option<&MacroUserIdStr<'_>>,
    ) -> Result<Vec<Label>, Self::Err> {
        self.track(
            "labels_by_thread_ids",
            self.inner.labels_by_thread_ids(thread_ids, reader),
        )
        .await
    }

    async fn link_by_fusionauth_and_macro_id(
        &self,
        fusionauth_user_id: &str,
        macro_id: MacroUserIdStr<'_>,
        provider: UserProvider,
    ) -> Result<Option<Link>, Self::Err> {
        self.track(
            "link_by_fusionauth_and_macro_id",
            self.inner
                .link_by_fusionauth_and_macro_id(fusionauth_user_id, macro_id, provider),
        )
        .await
    }

    async fn owned_link_for_thread(
        &self,
        thread_id: Uuid,
        macro_id: MacroUserIdStr<'_>,
    ) -> Result<Option<Link>, Self::Err> {
        self.track(
            "owned_link_for_thread",
            self.inner.owned_link_for_thread(thread_id, macro_id),
        )
        .await
    }

    async fn inboxes_for_macro_id(
        &self,
        macro_id: MacroUserIdStr<'_>,
    ) -> Result<Vec<Link>, Self::Err> {
        self.track(
            "inboxes_for_macro_id",
            self.inner.inboxes_for_macro_id(macro_id),
        )
        .await
    }

    async fn inbox_ids_among(
        &self,
        macro_id: MacroUserIdStr<'_>,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, Self::Err> {
        self.track("inbox_ids_among", self.inner.inbox_ids_among(macro_id, ids))
            .await
    }

    async fn thread_by_id(&self, thread_id: Uuid) -> Result<Option<ThreadRow>, Self::Err> {
        if self.failing_thread == Some(thread_id) {
            return Err(sqlx::Error::Protocol("injected thread failure".into()));
        }
        self.track("thread_by_id", self.inner.thread_by_id(thread_id))
            .await
    }

    async fn thread_metadata_by_ids(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<EmailThreadMetadata>, Self::Err> {
        self.track(
            "thread_metadata_by_ids",
            self.inner.thread_metadata_by_ids(thread_ids),
        )
        .await
    }

    async fn thread_mail_projections_by_ids(
        &self,
        viewer: MacroUserIdStr<'_>,
        thread_ids: &[Uuid],
    ) -> Result<Vec<EmailThreadMailProjection>, Self::Err> {
        self.track(
            "thread_mail_projections_by_ids",
            self.inner
                .thread_mail_projections_by_ids(viewer, thread_ids),
        )
        .await
    }

    async fn messages_by_thread_id_paginated(
        &self,
        thread_id: Uuid,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MessageRow>, Self::Err> {
        self.track(
            "messages_by_thread_id_paginated",
            self.inner
                .messages_by_thread_id_paginated(thread_id, offset, limit),
        )
        .await
    }

    async fn latest_content_message_rows(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<MessageRow>, Self::Err> {
        self.track(
            "latest_content_message_rows",
            self.inner.latest_content_message_rows(thread_ids),
        )
        .await
    }

    async fn cross_inbox_reply_drafts(
        &self,
        replying_to_ids: &[Uuid],
        link_ids: &[Uuid],
        exclude_thread_id: Uuid,
    ) -> Result<Vec<MessageRow>, Self::Err> {
        self.track(
            "cross_inbox_reply_drafts",
            self.inner
                .cross_inbox_reply_drafts(replying_to_ids, link_ids, exclude_thread_id),
        )
        .await
    }

    async fn senders_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContactInfo>, Self::Err> {
        self.track(
            "senders_by_message_ids",
            self.inner.senders_by_message_ids(message_ids),
        )
        .await
    }

    async fn recipients_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<RecipientsByMessageId, Self::Err> {
        if self
            .failing_message
            .is_some_and(|failing| message_ids.contains(&failing))
        {
            return Err(sqlx::Error::Protocol("injected recipients failure".into()));
        }
        self.track(
            "recipients_by_message_ids",
            self.inner.recipients_by_message_ids(message_ids),
        )
        .await
    }

    async fn labels_by_message_ids(
        &self,
        message_ids: &[Uuid],
        reader: Option<&MacroUserIdStr<'_>>,
    ) -> Result<HashMap<Uuid, Vec<MessageLabel>>, Self::Err> {
        self.track(
            "labels_by_message_ids",
            self.inner.labels_by_message_ids(message_ids, reader),
        )
        .await
    }

    async fn calendar_invitations_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, Vec<crate::domain::models::calendar_invitation::CalendarInvitation>>,
        Self::Err,
    > {
        self.track(
            "calendar_invitations_by_message_ids",
            self.inner.calendar_invitations_by_message_ids(message_ids),
        )
        .await
    }

    async fn message_timestamps(
        &self,
        message_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<MessageTimestamps>, Self::Err> {
        self.track(
            "message_timestamps",
            self.inner.message_timestamps(message_id, link_id),
        )
        .await
    }

    async fn attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<MessageAttachment>>, Self::Err> {
        self.track(
            "attachments_by_message_ids",
            self.inner.attachments_by_message_ids(message_ids),
        )
        .await
    }

    async fn draft_attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<AttachmentDraft>>, Self::Err> {
        self.track(
            "draft_attachments_by_message_ids",
            self.inner.draft_attachments_by_message_ids(message_ids),
        )
        .await
    }

    async fn forwarded_attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<AttachmentForwarded>>, Self::Err> {
        self.track(
            "forwarded_attachments_by_message_ids",
            self.inner.forwarded_attachments_by_message_ids(message_ids),
        )
        .await
    }

    async fn scheduled_sends_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, crate::domain::models::ScheduledSend>, Self::Err> {
        self.track(
            "scheduled_sends_by_message_ids",
            self.inner.scheduled_sends_by_message_ids(message_ids),
        )
        .await
    }

    async fn get_simple_message(
        &self,
        message_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<SimpleMessageInfo>, Self::Err> {
        self.track(
            "get_simple_message",
            self.inner.get_simple_message(message_id, link_ids),
        )
        .await
    }

    async fn message_id_for_client_draft_id(
        &self,
        client_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        self.track(
            "message_id_for_client_draft_id",
            self.inner
                .message_id_for_client_draft_id(client_id, link_ids),
        )
        .await
    }

    async fn thread_id_for_client_thread_id(
        &self,
        client_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        self.track(
            "thread_id_for_client_thread_id",
            self.inner
                .thread_id_for_client_thread_id(client_id, link_ids),
        )
        .await
    }

    async fn redirected_thread_id(
        &self,
        thread_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        self.track(
            "redirected_thread_id",
            self.inner.redirected_thread_id(thread_id, link_ids),
        )
        .await
    }

    async fn get_draft_replying_to(
        &self,
        link_id: Uuid,
        replying_to_id: Uuid,
    ) -> Result<Option<SimpleMessageInfo>, Self::Err> {
        self.track(
            "get_draft_replying_to",
            self.inner.get_draft_replying_to(link_id, replying_to_id),
        )
        .await
    }

    async fn draft_bound_to_another_handle(
        &self,
        draft_id: Uuid,
        link_id: Uuid,
        client_id: Uuid,
    ) -> Result<bool, Self::Err> {
        self.track(
            "draft_bound_to_another_handle",
            self.inner
                .draft_bound_to_another_handle(draft_id, link_id, client_id),
        )
        .await
    }

    async fn delete_draft_message(
        &self,
        message_id: Uuid,
        thread_db_id: Uuid,
        link_ids: &[Uuid],
        actor: Option<&str>,
        expected_generation: i32,
    ) -> Result<Option<DraftDeletion>, EmailErr> {
        self.track(
            "delete_draft_message",
            self.inner.delete_draft_message(
                message_id,
                thread_db_id,
                link_ids,
                actor,
                expected_generation,
            ),
        )
        .await
    }

    async fn upsert_contacts(
        &self,
        link_id: Uuid,
        addresses: ParsedAddresses,
    ) -> Result<UpsertedContacts, Self::Err> {
        self.track(
            "upsert_contacts",
            self.inner.upsert_contacts(link_id, addresses),
        )
        .await
    }

    async fn insert_message(
        &self,
        input: &ResolvedDraftInput,
        contacts: &UpsertedContacts,
        link_id: Uuid,
        new_thread: Option<ThreadRow>,
        is_draft: bool,
    ) -> Result<Option<SettledDraftIds>, EmailErr> {
        self.track(
            "insert_message",
            self.inner
                .insert_message(input, contacts, link_id, new_thread, is_draft),
        )
        .await
    }

    async fn get_label_by_id(
        &self,
        label_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<LinkLabel>, Self::Err> {
        self.track(
            "get_label_by_id",
            self.inner.get_label_by_id(label_id, link_id),
        )
        .await
    }

    async fn get_thread_label_messages(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
    ) -> Result<Vec<SimpleMessage>, Self::Err> {
        self.track(
            "get_thread_label_messages",
            self.inner.get_thread_label_messages(thread_id, link_id),
        )
        .await
    }

    async fn insert_message_labels_batch(
        &self,
        message_ids: &[Uuid],
        provider_label_id: &str,
        link_id: Uuid,
    ) -> Result<(), Self::Err> {
        self.track(
            "insert_message_labels_batch",
            self.inner
                .insert_message_labels_batch(message_ids, provider_label_id, link_id),
        )
        .await
    }

    async fn delete_message_labels_batch(
        &self,
        message_ids: &[Uuid],
        provider_label_id: &str,
        link_id: Uuid,
    ) -> Result<(), Self::Err> {
        self.track(
            "delete_message_labels_batch",
            self.inner
                .delete_message_labels_batch(message_ids, provider_label_id, link_id),
        )
        .await
    }

    async fn stage_thread_label_change(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
        provider_label_id: &str,
        add: bool,
        write_id: Uuid,
    ) -> Result<Option<StagedLabelChange>, Self::Err> {
        self.track(
            "stage_thread_label_change",
            self.inner.stage_thread_label_change(
                thread_id,
                link_id,
                provider_label_id,
                add,
                write_id,
            ),
        )
        .await
    }

    async fn revert_staged_label_change(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
        provider_label_id: &str,
        add: bool,
        write_id: Uuid,
        provider_message_ids: &[Uuid],
        local_message_ids: &[Uuid],
    ) -> Result<(), Self::Err> {
        self.track(
            "revert_staged_label_change",
            self.inner.revert_staged_label_change(
                thread_id,
                link_id,
                provider_label_id,
                add,
                write_id,
                provider_message_ids,
                local_message_ids,
            ),
        )
        .await
    }

    async fn update_message_read_status_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
        is_read: bool,
    ) -> Result<(), Self::Err> {
        self.track(
            "update_message_read_status_batch",
            self.inner
                .update_message_read_status_batch(message_ids, link_id, is_read),
        )
        .await
    }

    async fn update_thread_read_status(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
        is_read: bool,
    ) -> Result<(), Self::Err> {
        self.track(
            "update_thread_read_status",
            self.inner
                .update_thread_read_status(thread_id, link_id, is_read),
        )
        .await
    }

    async fn upsert_thread_user_history(
        &self,
        link_id: Uuid,
        thread_id: Uuid,
    ) -> Result<(), Self::Err> {
        self.track(
            "upsert_thread_user_history",
            self.inner.upsert_thread_user_history(link_id, thread_id),
        )
        .await
    }

    async fn update_message_starred_status_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
        is_starred: bool,
    ) -> Result<(), Self::Err> {
        self.track(
            "update_message_starred_status_batch",
            self.inner
                .update_message_starred_status_batch(message_ids, link_id, is_starred),
        )
        .await
    }

    async fn list_labels_by_link_id(&self, link_id: Uuid) -> Result<Vec<LinkLabel>, Self::Err> {
        self.track(
            "list_labels_by_link_id",
            self.inner.list_labels_by_link_id(link_id),
        )
        .await
    }

    async fn delete_scheduled_messages_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
    ) -> Result<Vec<Uuid>, Self::Err> {
        self.track(
            "delete_scheduled_messages_batch",
            self.inner
                .delete_scheduled_messages_batch(message_ids, link_id),
        )
        .await
    }

    async fn update_thread_project(
        &self,
        thread_id: Uuid,
        project_id: Option<&str>,
    ) -> Result<bool, Self::Err> {
        self.track(
            "update_thread_project",
            self.inner.update_thread_project(thread_id, project_id),
        )
        .await
    }

    async fn get_thread_project_id(&self, thread_id: Uuid) -> Result<Option<String>, Self::Err> {
        self.track(
            "get_thread_project_id",
            self.inner.get_thread_project_id(thread_id),
        )
        .await
    }

    async fn touch_project_updated_at(&self, project_id: &str) -> Result<(), Self::Err> {
        self.track(
            "touch_project_updated_at",
            self.inner.touch_project_updated_at(project_id),
        )
        .await
    }

    async fn upsert_email_filter(
        &self,
        link_id: Uuid,
        input: UpsertEmailFilterInput,
    ) -> Result<crate::domain::models::email_filter::EmailFilterChange<EmailFilter>, Self::Err>
    {
        self.track(
            "upsert_email_filter",
            self.inner.upsert_email_filter(link_id, input),
        )
        .await
    }

    async fn delete_email_filter(
        &self,
        filter_id: Uuid,
        link_id: Uuid,
    ) -> Result<crate::domain::models::email_filter::EmailFilterChange<bool>, Self::Err> {
        self.track(
            "delete_email_filter",
            self.inner.delete_email_filter(filter_id, link_id),
        )
        .await
    }

    async fn list_email_filters(&self, link_id: Uuid) -> Result<Vec<EmailFilter>, Self::Err> {
        self.track("list_email_filters", self.inner.list_email_filters(link_id))
            .await
    }

    async fn fetch_email_settings(&self, link_id: Uuid) -> Result<LinkEmailSettings, EmailErr> {
        self.track(
            "fetch_email_settings",
            self.inner.fetch_email_settings(link_id),
        )
        .await
    }
}
