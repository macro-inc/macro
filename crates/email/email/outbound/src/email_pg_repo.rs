use email_core::{
    models::email_filter::EmailFilterChange,
    models::{
        Attachment, AttachmentDraft, AttachmentForwarded, Contact, ContactInfo, DraftDeletion,
        EmailErr, EmailFilter, EmailInboxDetails, EmailThreadMailProjection, EmailThreadMetadata,
        EmailThreadPreview, Label, Link, LinkLabel, MessageAttachment, MessageLabel, MessageRow,
        MessageTimestamps, ParsedAddresses, PreviewCursorQuery, RawEmailRecipientScore,
        ResolvedDraftInput, SettledDraftIds, SimpleMessage, SimpleMessageInfo, StagedLabelChange,
        ThreadRow, UpsertEmailFilterInput, UpsertedContacts, UserProvider,
    },
    ports::{
        DraftAttachmentRepo, EmailRepo, EmailUserRepo, LinkEmailSettings, RecipientsByMessageId,
    },
};
use entity_access_core::ports::UserSourceIds;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgConnection, PgPool};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

#[cfg(feature = "mailbox")]
mod attachment_access;
mod attachment_cleanup;
mod client_id_mapping;
#[cfg(feature = "mailbox")]
mod connection;
mod contact;
mod db_types;
pub(crate) mod draft;
mod draft_attachments;
mod draft_resolution;
#[cfg(feature = "mailbox")]
mod draft_transfer;
mod dynamic;
mod email_filter;
mod followup;
mod label;
mod link;
pub(super) mod mailbox_action;
mod message;
mod message_body;
mod sender_name;
pub(super) use sender_name::stored_sender_name;
#[cfg(feature = "mailbox")]
mod message_source;
mod preview;
mod preview_views;
mod project;
mod recipient_scores;
mod scheduled;
mod send_attempt;
pub(super) mod sender_policy;
mod settings;
mod thread;

#[cfg(test)]
mod test;

pub(crate) type RuleDiscoveryPort =
    dyn crm_core::email_rule_discovery::EmailRuleDiscoveryService<PgConnection>;

/// Opens a transaction that gives up on a lock it cannot get within 5 s
/// (SQLSTATE 55P03). Every user write that locks an inbox's link row runs in
/// one, so a request queued behind a long lock holder returns a retryable
/// error instead of holding a pooled connection.
pub(super) async fn begin(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Whether a statement gave up waiting for a lock.
pub(super) fn is_lock_timeout(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code == email_core::models::error::LOCK_NOT_AVAILABLE)
}

/// A lock timeout is a busy inbox the user can retry, not an outage.
pub(super) fn contended(error: EmailErr) -> EmailErr {
    match error {
        EmailErr::RepoErr(cause)
            if cause
                .chain()
                .filter_map(|cause| cause.downcast_ref::<sqlx::Error>())
                .any(is_lock_timeout) =>
        {
            EmailErr::Contended
        }
        error => error,
    }
}

fn repo_error(error: sqlx::Error) -> EmailErr {
    contended(EmailErr::RepoErr(error.into()))
}

/// Internal read errors preserve resource failures until the domain boundary.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PreviewReadError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Rules(#[from] crm_core::model::CrmError),
    #[error("selected email rule discovery is not configured")]
    RuleDiscoveryUnavailable,
    #[error("selected email rule discovery is incomplete")]
    IncompleteRuleDiscovery,
    #[error("selected email rule discovery requires a team scope")]
    MissingTeamScope,
    #[error("team email read deadline exceeded")]
    ReadDeadlineExceeded,
}

impl From<PreviewReadError> for EmailErr {
    fn from(error: PreviewReadError) -> Self {
        match error {
            PreviewReadError::Rules(crm_core::model::CrmError::EmailRuleLimitExceeded(limit)) => {
                Self::EmailRuleLimitExceeded(limit)
            }
            other => Self::RepoErr(anyhow::Error::new(other)),
        }
    }
}

#[derive(Clone)]
pub struct EmailPgRepo {
    pool: PgPool,
    rule_discovery: Option<Arc<RuleDiscoveryPort>>,
    /// Entity-access sources supplied by the composition root.
    source_ids: Arc<dyn UserSourceIds>,
    action_chunking: email_core::models::mailbox_action::MailboxActionChunking,
}

impl EmailPgRepo {
    pub fn new(pool: PgPool, source_ids: Arc<dyn UserSourceIds>) -> Self {
        EmailPgRepo {
            pool,
            rule_discovery: None,
            source_ids,
            action_chunking: Default::default(),
        }
    }

    /// Inject the default-off organization chunking switch from composition.
    pub fn with_action_chunking(
        mut self,
        switch: email_core::models::mailbox_action::MailboxActionChunking,
    ) -> Self {
        self.action_chunking = switch;
        self
    }

    /// Configure the owning CRM domain's discovery in composition. Selected
    /// reads fail closed without it; all-mail reads never invoke this port.
    pub fn with_rule_discovery(mut self, discovery: Arc<RuleDiscoveryPort>) -> Self {
        self.rule_discovery = Some(discovery);
        self
    }

    pub async fn link_by_fusionauth_email_provider(
        &self,
        fusionauth_user_id: &str,
        email_address: &str,
        provider: UserProvider,
    ) -> Result<Option<Link>, sqlx::Error> {
        link::link_by_fusionauth_email_provider(
            &self.pool,
            fusionauth_user_id,
            email_address,
            provider,
        )
        .await
    }
}

impl EmailUserRepo for EmailPgRepo {
    async fn user_sender_filters(&self, link_id: Uuid) -> Result<Vec<EmailFilter>, EmailErr> {
        email_filter::list_email_filters(&self.pool, link_id)
            .await
            .map_err(|error| EmailErr::RepoErr(error.into()))
    }
    async fn user_accessible_inboxes(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Link>, EmailErr> {
        link::inboxes_for_macro_id(&self.pool, macro_id)
            .await
            .map_err(|error| EmailErr::RepoErr(error.into()))
    }

    async fn user_usable_inboxes(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Link>, EmailErr> {
        link::usable_inboxes_for_macro_id(&self.pool, macro_id)
            .await
            .map_err(|error| EmailErr::RepoErr(error.into()))
    }

    async fn user_labels_for_link(&self, link_id: Uuid) -> Result<Vec<LinkLabel>, EmailErr> {
        label::list_labels_by_link_id(&self.pool, link_id)
            .await
            .map_err(|error| EmailErr::RepoErr(error.into()))
    }

    async fn user_inbox_details(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<EmailInboxDetails>, EmailErr> {
        link::inbox_details_for_macro_id(&self.pool, &macro_id)
            .await
            .map_err(EmailErr::RepoErr)
    }

    async fn user_email_recipient_scores_for_links(
        &self,
        link_ids: &[Uuid],
        excluded_emails: &[String],
        per_link_message_limit: usize,
        limit: usize,
    ) -> Result<Vec<RawEmailRecipientScore>, EmailErr> {
        recipient_scores::recipient_scores_for_links(
            &self.pool,
            link_ids,
            excluded_emails,
            per_link_message_limit,
            limit,
        )
        .await
        .map_err(|error| EmailErr::RepoErr(error.into()))
    }
}

impl EmailRepo for EmailPgRepo {
    async fn imap_sender_name(
        &self,
        link_id: Uuid,
    ) -> Result<Option<email_core::models::SenderDisplayName>, EmailErr> {
        self.sender_name_for_link(link_id).await
    }

    async fn redirected_thread_id(
        &self,
        thread_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        client_id_mapping::redirected_thread_id(&self.pool, thread_id, link_ids).await
    }

    async fn commit_sender_policy(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
        sender: &str,
        blocked: bool,
        important: Option<bool>,
    ) -> Result<(), EmailErr> {
        sender_policy::commit(&self.pool, actor, link, sender, blocked, important)
            .await
            .map_err(repo_error)
    }

    async fn commit_message_resolution(
        &self,
        actor: &MacroUserIdStr<'_>,
        plan: email_core::models::mailbox_operation::MessageResolutionPlan,
    ) -> Result<Uuid, EmailErr> {
        draft_resolution::commit(&self.pool, actor, plan)
            .await
            .map_err(contended)
    }
    async fn message_operation_facts(
        &self,
        ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, email_core::models::mailbox_operation::MessageOperationFacts>,
        Self::Err,
    > {
        draft::operation_facts(&self.pool, ids).await
    }
    async fn thread_mailbox_operations(
        &self,
        link: Uuid,
        thread: Uuid,
    ) -> Result<Vec<email_core::models::mailbox_action::MailboxOperation>, Self::Err> {
        mailbox_action::operations(&self.pool, link, thread).await
    }
    async fn mailbox_action_messages(
        &self,
        link_id: Uuid,
        thread_id: Uuid,
    ) -> Result<Vec<email_core::models::mailbox_action::MailboxActionMessage>, Self::Err> {
        mailbox_action::messages(&self.pool, link_id, thread_id).await
    }
    async fn enqueue_mailbox_action(
        &self,
        link_id: Uuid,
        actor: MacroUserIdStr<'_>,
        action: &email_core::models::mailbox_action::MailboxAction,
        targets: &[email_core::models::mailbox_action::MailboxActionTarget],
    ) -> Result<Uuid, EmailErr> {
        mailbox_action::enqueue(
            &self.pool,
            link_id,
            actor,
            action,
            targets,
            self.action_chunking.enabled(),
        )
        .await
        .map_err(repo_error)
    }
    type Err = sqlx::Error;

    async fn fetch_email_settings(
        &self,
        link_id: Uuid,
        sender: &str,
    ) -> Result<LinkEmailSettings, EmailErr> {
        settings::fetch_email_settings(&self.pool, link_id, sender)
            .await
            .map_err(|error| EmailErr::RepoErr(error.into()))
    }

    async fn previews_for_view_cursor(
        &self,
        query: PreviewCursorQuery,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<EmailThreadPreview>, EmailErr> {
        self.previews_page_for_view_cursor(query, user_id)
            .await
            .map(|page| page.previews)
    }

    async fn previews_page_for_view_cursor(
        &self,
        query: PreviewCursorQuery,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<email_core::models::PreviewCursorPage, EmailErr> {
        preview::previews_for_view_cursor(
            &self.pool,
            &*self.source_ids,
            query,
            user_id,
            self.rule_discovery.as_deref(),
        )
        .await
        .map_err(EmailErr::from)
    }

    async fn attachments_by_thread_ids(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<Attachment>, Self::Err> {
        preview::attachments_by_thread_ids(&self.pool, thread_ids).await
    }

    async fn contacts_by_thread_ids(&self, thread_ids: &[Uuid]) -> Result<Vec<Contact>, Self::Err> {
        preview::contacts_by_thread_ids(&self.pool, thread_ids).await
    }

    async fn labels_by_thread_ids(
        &self,
        thread_ids: &[Uuid],
        reader: Option<&MacroUserIdStr<'_>>,
    ) -> Result<Vec<Label>, Self::Err> {
        preview::labels_by_thread_ids(&self.pool, thread_ids, reader).await
    }

    async fn link_by_fusionauth_and_macro_id(
        &self,
        fusionauth_user_id: &str,
        macro_id: MacroUserIdStr<'_>,
        provider: UserProvider,
    ) -> Result<Option<Link>, Self::Err> {
        link::link_by_fusionauth_and_macro_id(&self.pool, fusionauth_user_id, macro_id, provider)
            .await
    }

    async fn owned_link_for_thread(
        &self,
        thread_id: Uuid,
        macro_id: MacroUserIdStr<'_>,
    ) -> Result<Option<Link>, Self::Err> {
        link::owned_link_for_thread(&self.pool, thread_id, macro_id).await
    }

    async fn inboxes_for_macro_id(
        &self,
        macro_id: MacroUserIdStr<'_>,
    ) -> Result<Vec<Link>, Self::Err> {
        link::inboxes_for_macro_id(&self.pool, macro_id).await
    }

    async fn inbox_ids_among(
        &self,
        macro_id: MacroUserIdStr<'_>,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, Self::Err> {
        link::inbox_ids_among(&self.pool, macro_id, ids).await
    }

    async fn thread_by_id(&self, thread_id: Uuid) -> Result<Option<ThreadRow>, Self::Err> {
        thread::thread_by_id(&self.pool, thread_id).await
    }

    async fn thread_metadata_by_ids(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<EmailThreadMetadata>, Self::Err> {
        thread::thread_metadata_by_ids(&self.pool, thread_ids).await
    }

    async fn thread_mail_projections_by_ids(
        &self,
        viewer: MacroUserIdStr<'_>,
        thread_ids: &[Uuid],
    ) -> Result<Vec<EmailThreadMailProjection>, Self::Err> {
        thread::thread_mail_projections_by_ids(&self.pool, viewer, thread_ids).await
    }

    async fn messages_by_thread_id_paginated(
        &self,
        thread_id: Uuid,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MessageRow>, Self::Err> {
        thread::messages_by_thread_id_paginated(&self.pool, thread_id, offset, limit).await
    }

    async fn latest_content_message_rows(
        &self,
        thread_ids: &[Uuid],
    ) -> Result<Vec<MessageRow>, Self::Err> {
        thread::latest_content_message_rows(&self.pool, thread_ids).await
    }

    async fn cross_inbox_reply_drafts(
        &self,
        replying_to_ids: &[Uuid],
        link_ids: &[Uuid],
        exclude_thread_id: Uuid,
    ) -> Result<Vec<MessageRow>, Self::Err> {
        thread::cross_inbox_reply_drafts(&self.pool, replying_to_ids, link_ids, exclude_thread_id)
            .await
    }

    async fn senders_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContactInfo>, Self::Err> {
        message::senders_by_message_ids(&self.pool, message_ids).await
    }

    async fn recipients_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<RecipientsByMessageId, Self::Err> {
        message::recipients_by_message_ids(&self.pool, message_ids).await
    }

    async fn labels_by_message_ids(
        &self,
        message_ids: &[Uuid],
        reader: Option<&MacroUserIdStr<'_>>,
    ) -> Result<HashMap<Uuid, Vec<MessageLabel>>, Self::Err> {
        message::labels_by_message_ids(&self.pool, message_ids, reader).await
    }

    async fn calendar_invitations_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, Vec<email_core::models::calendar_invitation::CalendarInvitation>>,
        Self::Err,
    > {
        crate::invitation_pg::load(&self.pool, message_ids).await
    }

    async fn attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<MessageAttachment>>, Self::Err> {
        message::attachments_by_message_ids(&self.pool, message_ids).await
    }

    async fn message_timestamps(
        &self,
        message_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<MessageTimestamps>, Self::Err> {
        message::message_timestamps(&self.pool, message_id, link_id).await
    }

    async fn draft_attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<AttachmentDraft>>, Self::Err> {
        message::draft_attachments_by_message_ids(&self.pool, message_ids).await
    }

    async fn forwarded_attachments_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<AttachmentForwarded>>, Self::Err> {
        message::forwarded_attachments_by_message_ids(&self.pool, message_ids).await
    }

    async fn scheduled_sends_by_message_ids(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, email_core::models::ScheduledSend>, Self::Err> {
        message::scheduled_sends_by_message_ids(&self.pool, message_ids).await
    }

    async fn get_simple_message(
        &self,
        message_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<SimpleMessageInfo>, Self::Err> {
        message::get_simple_message(&self.pool, message_id, link_ids).await
    }

    async fn unsent_draft_ids(
        &self,
        message_ids: &[Uuid],
        link_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, Self::Err> {
        message::unsent_draft_ids(&self.pool, message_ids, link_ids).await
    }

    async fn message_id_for_client_draft_id(
        &self,
        client_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        client_id_mapping::message_id_for_client_draft_id(&self.pool, client_id, link_ids).await
    }

    async fn thread_id_for_client_thread_id(
        &self,
        client_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Option<Uuid>, Self::Err> {
        client_id_mapping::thread_id_for_client_thread_id(&self.pool, client_id, link_ids).await
    }

    async fn get_draft_replying_to(
        &self,
        link_id: Uuid,
        replying_to_id: Uuid,
    ) -> Result<Option<SimpleMessageInfo>, Self::Err> {
        message::get_draft_replying_to(&self.pool, link_id, replying_to_id).await
    }

    async fn draft_bound_to_another_handle(
        &self,
        draft_id: Uuid,
        link_id: Uuid,
        client_id: Uuid,
    ) -> Result<bool, Self::Err> {
        client_id_mapping::draft_bound_to_another_handle(&self.pool, draft_id, link_id, client_id)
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
        message::delete_draft_message(
            &self.pool,
            message_id,
            thread_db_id,
            link_ids,
            actor,
            expected_generation,
        )
        .await
        .map_err(repo_error)
    }

    async fn upsert_contacts(
        &self,
        link_id: Uuid,
        addresses: ParsedAddresses,
    ) -> Result<UpsertedContacts, Self::Err> {
        contact::upsert_contacts(&self.pool, link_id, addresses).await
    }

    async fn insert_message(
        &self,
        input: &ResolvedDraftInput,
        contacts: &UpsertedContacts,
        link_id: Uuid,
        new_thread: Option<ThreadRow>,
        is_draft: bool,
    ) -> Result<Option<SettledDraftIds>, EmailErr> {
        draft::insert_message(&self.pool, input, contacts, link_id, new_thread, is_draft)
            .await
            .map_err(contended)
    }

    async fn insert_macro_reply_draft(
        &self,
        input: &ResolvedDraftInput,
        contacts: &UpsertedContacts,
        link_id: Uuid,
        new_thread: Option<ThreadRow>,
        origin: &email_core::draft_reply::MacroDraftOrigin,
    ) -> Result<email_core::draft_reply::MacroDraftInsert, EmailErr> {
        draft::insert_macro_reply_draft(&self.pool, input, contacts, link_id, new_thread, origin)
            .await
            .map_err(contended)
    }

    async fn get_label_by_id(
        &self,
        label_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<LinkLabel>, Self::Err> {
        label::get_label_by_id(&self.pool, label_id, link_id).await
    }

    async fn get_thread_label_messages(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
    ) -> Result<Vec<SimpleMessage>, Self::Err> {
        label::get_thread_label_messages(&self.pool, thread_id, link_id).await
    }

    async fn insert_message_labels_batch(
        &self,
        message_ids: &[Uuid],
        provider_label_id: &str,
        link_id: Uuid,
    ) -> Result<(), Self::Err> {
        label::insert_message_labels_batch(&self.pool, message_ids, provider_label_id, link_id)
            .await
    }

    async fn delete_message_labels_batch(
        &self,
        message_ids: &[Uuid],
        provider_label_id: &str,
        link_id: Uuid,
    ) -> Result<(), Self::Err> {
        label::delete_message_labels_batch(&self.pool, message_ids, provider_label_id, link_id)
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
        label::stage_thread_label_change(
            &self.pool,
            thread_id,
            link_id,
            provider_label_id,
            add,
            write_id,
        )
        .await
    }

    async fn stage_gmail_folder_move(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
        folder_move: email_core::models::mailbox_action::GmailFolderMove,
    ) -> Result<Option<Vec<email_core::models::StagedGmailLabelWrite>>, Self::Err> {
        label::stage_gmail_folder_move(&self.pool, thread_id, link_id, folder_move).await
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
        label::revert_staged_label_change(
            &self.pool,
            thread_id,
            link_id,
            provider_label_id,
            add,
            write_id,
            provider_message_ids,
            local_message_ids,
        )
        .await
    }

    async fn update_message_read_status_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
        is_read: bool,
    ) -> Result<(), Self::Err> {
        label::update_message_read_status_batch(&self.pool, message_ids, link_id, is_read).await
    }

    async fn update_thread_read_status(
        &self,
        thread_id: Uuid,
        link_id: Uuid,
        is_read: bool,
    ) -> Result<(), Self::Err> {
        thread::update_thread_read_status(&self.pool, thread_id, link_id, is_read).await
    }

    async fn upsert_thread_user_history(
        &self,
        link_id: Uuid,
        thread_id: Uuid,
    ) -> Result<(), Self::Err> {
        let mut connection = self.pool.acquire().await?;
        thread::upsert_user_history(&mut connection, link_id, thread_id).await
    }

    async fn update_message_starred_status_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
        is_starred: bool,
    ) -> Result<(), Self::Err> {
        label::update_message_starred_status_batch(&self.pool, message_ids, link_id, is_starred)
            .await
    }

    async fn list_labels_by_link_id(&self, link_id: Uuid) -> Result<Vec<LinkLabel>, Self::Err> {
        label::list_labels_by_link_id(&self.pool, link_id).await
    }

    async fn delete_scheduled_messages_batch(
        &self,
        message_ids: &[Uuid],
        link_id: Uuid,
    ) -> Result<Vec<Uuid>, Self::Err> {
        label::delete_scheduled_messages_batch(&self.pool, message_ids, link_id).await
    }

    async fn update_thread_project(
        &self,
        thread_id: Uuid,
        project_id: Option<&str>,
    ) -> Result<bool, Self::Err> {
        thread::update_thread_project(&self.pool, thread_id, project_id).await
    }

    async fn get_thread_project_id(&self, thread_id: Uuid) -> Result<Option<String>, Self::Err> {
        thread::get_thread_project_id(&self.pool, thread_id).await
    }

    async fn touch_project_updated_at(&self, project_id: &str) -> Result<(), Self::Err> {
        project::touch_project_updated_at(&self.pool, project_id).await
    }

    async fn upsert_email_filter(
        &self,
        link_id: Uuid,
        input: UpsertEmailFilterInput,
    ) -> Result<EmailFilterChange<EmailFilter>, Self::Err> {
        // One transaction: the override and the is_signal resync it feeds
        // must land together, or a resync failure leaves stale flags.
        let mut tx = email_filter::begin_change(&self.pool).await?;

        let filter = if let Some(address) = &input.email_address {
            email_filter::upsert_email_filter_by_address(
                &mut tx,
                link_id,
                address,
                input.is_important,
            )
            .await?
        } else if let Some(domain) = &input.email_domain {
            email_filter::upsert_email_filter_by_domain(
                &mut tx,
                link_id,
                domain,
                input.is_important,
            )
            .await?
        } else {
            unreachable!(
                "UpsertEmailFilterInput must have either email_address or email_domain; validated by service layer"
            )
        };

        let changed_thread_ids = email_filter::resync_signal_flags_for_sender(
            &mut tx,
            link_id,
            filter.email_address.as_deref(),
            filter.email_domain.as_deref(),
        )
        .await?;

        tx.commit().await?;
        Ok(EmailFilterChange::new(filter, changed_thread_ids))
    }

    async fn delete_email_filter(
        &self,
        filter_id: Uuid,
        link_id: Uuid,
    ) -> Result<EmailFilterChange<bool>, Self::Err> {
        let mut tx = email_filter::begin_change(&self.pool).await?;

        let deleted = email_filter::delete_email_filter(&mut tx, filter_id, link_id).await?;

        let changed_thread_ids = if let Some(target) = &deleted {
            email_filter::resync_signal_flags_for_sender(
                &mut tx,
                link_id,
                target.email_address.as_deref(),
                target.email_domain.as_deref(),
            )
            .await?
        } else {
            Vec::new()
        };

        tx.commit().await?;
        Ok(EmailFilterChange::new(
            deleted.is_some(),
            changed_thread_ids,
        ))
    }

    async fn list_email_filters(&self, link_id: Uuid) -> Result<Vec<EmailFilter>, Self::Err> {
        email_filter::list_email_filters(&self.pool, link_id).await
    }
}

impl DraftAttachmentRepo for EmailPgRepo {
    type Err = sqlx::Error;

    async fn insert_draft_attachment(
        &self,
        link_id: Uuid,
        attachment: &AttachmentDraft,
    ) -> Result<(), Self::Err> {
        message::insert_draft_attachment(&self.pool, link_id, attachment).await
    }
}
