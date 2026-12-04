pub mod attachments;
mod draft;
mod followup;
mod previews;
mod send;
mod send_attempt;
mod senders;
mod sending_inbox;
pub(crate) mod signature;
mod thread;
mod thread_labels;
mod user;

#[cfg(test)]
mod test;

/// Unified entity-mutation capability impls.
mod entity_mutation;

use crate::domain::{
    events::{
        EmailMacroEvent, ThreadProjectChangedMetadata, ThreadsReindexReason,
        ThreadsReindexRequestedMetadata,
    },
    models::email_filter::EmailFilterChange,
    models::{
        CreateDraftInput, CreatedDraft, EmailErr, EmailFilter, EmailFilterWrite,
        EmailThreadMailProjection, EmailThreadMetadata, EnrichedEmailThreadPreview,
        GetEmailsRequest, Link, LinkLabel, ParsedMessage, ParsedThread, ResolvedSendingInbox,
        SenderPolicy, SendingInboxRequest, Thread, UpdateThreadLabelsResult,
        UpsertEmailFilterInput,
    },
    ports::{
        EmailContentService, EmailMessageEnqueuer, EmailRepo, EmailService,
        EmailThreadMailProjectionService, EmailThreadMetadataService, EmailThreadPreviewService,
    },
};
use crm::domain::service::CrmService;
use entity_access::domain::models::{
    AccessLevel, EditAccessLevel, EntityAccessReceipt, EntityPermission, ViewAccessLevel,
};
use entity_access_management::domain::ports::EntityAccessManagementService;
use frecency::domain::ports::FrecencyQueryService;
use macro_event_broker::{MacroEventBroker, NoopMacroEventBroker};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use models_pagination::{PaginatedCursor, SimpleSortMethod};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

fn changed_project_ids<'a>(
    old_project_id: Option<&'a str>,
    new_project_id: Option<&'a str>,
) -> Vec<&'a str> {
    if old_project_id == new_project_id {
        return Vec::new();
    }

    let mut seen = HashSet::new();
    [old_project_id, new_project_id]
        .into_iter()
        .flatten()
        .filter(|project_id| !project_id.is_empty() && seen.insert(*project_id))
        .collect()
}

#[derive(Clone)]
pub struct EmailServiceImpl<T, U, E, CS, Eam, B = NoopMacroEventBroker> {
    pub(crate) email_repo: T,
    pub(crate) frecency_service: U,
    pub(crate) enqueuer: E,
    pub(crate) crm_service: CS,
    pub(crate) entity_access_management_service: Eam,
    pub(crate) macro_event_broker: B,
    pub(crate) sent_undo_delay_secs: u32,
    pub(crate) sender_provider: std::sync::Arc<dyn crate::domain::senders::EmailSenderProvider>,
    pub(crate) shared_thread_replies:
        std::sync::Arc<dyn crate::domain::shared_thread_replies::SharedThreadReplyAccess>,
}

impl<T, U, E, CS, Eam> EmailServiceImpl<T, U, E, CS, Eam>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
{
    pub fn new(
        email_repo: T,
        frecency_service: U,
        enqueuer: E,
        crm_service: CS,
        entity_access_management_service: Eam,
        sent_undo_delay_secs: u32,
    ) -> EmailServiceImpl<T, U, E, CS, Eam> {
        EmailServiceImpl {
            email_repo,
            frecency_service,
            enqueuer,
            crm_service,
            entity_access_management_service,
            macro_event_broker: NoopMacroEventBroker,
            sent_undo_delay_secs,
            sender_provider: std::sync::Arc::new(
                crate::domain::senders::UnavailableEmailSenderProvider,
            ),
            shared_thread_replies: std::sync::Arc::new(
                crate::domain::shared_thread_replies::NoSharedThreadReplies,
            ),
        }
    }
}

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B> {
    /// Configure the provider used to discover and authorize alternate senders.
    pub fn with_sender_provider(
        mut self,
        provider: impl crate::domain::senders::EmailSenderProvider,
    ) -> Self {
        self.sender_provider = std::sync::Arc::new(provider);
        self
    }

    /// Let callers reply to threads shared with them at edit access.
    pub fn with_shared_thread_replies(
        mut self,
        access: impl crate::domain::shared_thread_replies::SharedThreadReplyAccess,
    ) -> Self {
        self.shared_thread_replies = std::sync::Arc::new(access);
        self
    }

    /// Replace the event broker used to publish `macro.email` events.
    /// [`new`](Self::new) starts with a [`NoopMacroEventBroker`].
    pub fn with_macro_event_broker<B2: MacroEventBroker>(
        self,
        macro_event_broker: B2,
    ) -> EmailServiceImpl<T, U, E, CS, Eam, B2> {
        EmailServiceImpl {
            email_repo: self.email_repo,
            frecency_service: self.frecency_service,
            enqueuer: self.enqueuer,
            crm_service: self.crm_service,
            entity_access_management_service: self.entity_access_management_service,
            macro_event_broker,
            sent_undo_delay_secs: self.sent_undo_delay_secs,
            sender_provider: self.sender_provider,
            shared_thread_replies: self.shared_thread_replies,
        }
    }

    /// Publish an email event to the `macro.email` topic, logging and
    /// dropping failures — event emission must never fail the operation.
    pub(crate) fn publish_email_event(&self, event: &EmailMacroEvent)
    where
        B: MacroEventBroker,
    {
        let _ = self
            .macro_event_broker
            .send_event(event)
            .inspect_err(|e| tracing::error!(error=?e, "failed to publish email macro event"));
    }

    #[tracing::instrument(
        name = "email.sender_filter.publish_thread_updates",
        skip_all,
        fields(thread_count = change.changed_thread_ids.len(), truncated = change.truncated)
    )]
    fn publish_sender_filter_changes<F>(&self, link: &Link, change: &EmailFilterChange<F>)
    where
        B: MacroEventBroker,
    {
        const REINDEX_BATCH_SIZE: usize = 50;

        if change.truncated {
            tracing::warn!("sender filter changed more threads than the realtime limit");
        }

        for thread_ids in change.changed_thread_ids.chunks(REINDEX_BATCH_SIZE) {
            self.publish_email_event(&EmailMacroEvent::threads_reindex_requested(
                ThreadsReindexRequestedMetadata {
                    link_id: link.id,
                    owner: link.macro_id.clone(),
                    thread_ids: thread_ids.to_vec(),
                    reason: ThreadsReindexReason::ProviderChanged,
                },
            ));
        }
    }
}

pub(crate) const MAX_SENDER_ADDRESS_LEN: usize = 320;

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B> {
    pub(crate) fn validate_sender_address(addr: &str) -> Result<String, EmailErr> {
        let addr = addr.trim().to_lowercase();
        if addr.is_empty() {
            return Err(EmailErr::InvalidEmailFilter(
                "Email address cannot be empty".to_string(),
            ));
        }
        if !addr.contains('@') {
            return Err(EmailErr::InvalidEmailFilter(
                "Invalid email address format".to_string(),
            ));
        }
        if addr.len() > MAX_SENDER_ADDRESS_LEN {
            return Err(EmailErr::InvalidEmailFilter(
                "Email address is too long".to_string(),
            ));
        }
        Ok(addr)
    }

    /// Validate and normalize email filter input.
    fn validate_email_filter_input(
        input: UpsertEmailFilterInput,
    ) -> Result<UpsertEmailFilterInput, EmailErr> {
        match (&input.email_address, &input.email_domain) {
            (Some(addr), None) => {
                let addr = Self::validate_sender_address(addr)?;
                Ok(UpsertEmailFilterInput {
                    email_address: Some(addr),
                    email_domain: None,
                    is_important: input.is_important,
                })
            }
            (None, Some(domain)) => {
                let domain = domain.trim().to_lowercase();
                if domain.is_empty() {
                    return Err(EmailErr::InvalidEmailFilter(
                        "Email domain cannot be empty".to_string(),
                    ));
                }
                if domain.contains('@') {
                    return Err(EmailErr::InvalidEmailFilter(
                        "Domain must not contain '@'; use email_address for full addresses"
                            .to_string(),
                    ));
                }
                if domain.len() > 255 {
                    return Err(EmailErr::InvalidEmailFilter(
                        "Email domain is too long".to_string(),
                    ));
                }
                Ok(UpsertEmailFilterInput {
                    email_address: None,
                    email_domain: Some(domain),
                    is_important: input.is_important,
                })
            }
            _ => Err(EmailErr::InvalidEmailFilter(
                "Exactly one of email_address or email_domain must be provided".to_string(),
            )),
        }
    }
}

impl<T, U, E, CS, Eam, B> EmailService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
    anyhow::Error: From<E::Err>,
{
    async fn resolve_thread_read_id(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> Result<Uuid, EmailErr> {
        self.resolve_thread_read_id_impl(macro_id, thread_id).await
    }

    async fn get_email_thread_previews(
        &self,
        req: GetEmailsRequest,
    ) -> Result<PaginatedCursor<EnrichedEmailThreadPreview, Uuid, SimpleSortMethod, ()>, EmailErr>
    {
        self.get_email_thread_previews_impl(req).await
    }

    async fn message_operation_status(
        &self,
        actor: MacroUserIdStr<'static>,
        message_id: Uuid,
    ) -> Result<Option<crate::domain::models::mailbox_operation::MessageOperationStatus>, EmailErr>
    {
        self.message_operation_status_impl(actor, message_id).await
    }

    async fn resolve_message_operation(
        &self,
        actor: MacroUserIdStr<'static>,
        request: crate::domain::models::mailbox_operation::MessageResolutionRequest,
    ) -> Result<Uuid, EmailErr> {
        self.resolve_message_operation_impl(actor, request).await
    }

    async fn get_link_by_auth_id_and_macro_id(
        &self,
        auth_id: &str,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<Option<crate::domain::models::Link>, EmailErr> {
        self.get_link_by_auth_id_and_macro_id_impl(auth_id, macro_id)
            .await
    }

    async fn get_inboxes_for_macro_id(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<Vec<crate::domain::models::Link>, EmailErr> {
        self.email_repo
            .inboxes_for_macro_id(macro_id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))
    }

    async fn resolve_sending_inbox(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        request: SendingInboxRequest<'_>,
    ) -> Result<ResolvedSendingInbox, EmailErr> {
        self.resolve_sending_inbox_impl(macro_id, request).await
    }

    async fn get_owned_link_for_thread(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        thread_id: uuid::Uuid,
    ) -> Result<Option<crate::domain::models::Link>, EmailErr> {
        self.email_repo
            .owned_link_for_thread(thread_id, macro_id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))
    }

    async fn get_thread_with_messages(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<Thread>, EmailErr> {
        self.get_thread_with_messages_impl(receipt, offset, limit)
            .await
    }

    async fn get_thread_parsed(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<ParsedThread>, EmailErr> {
        self.get_thread_parsed_impl(receipt, offset, limit).await
    }

    async fn create_draft(
        &self,
        link: &Link,
        accessible_inboxes: &[Link],
        input: CreateDraftInput,
    ) -> Result<CreatedDraft, EmailErr> {
        self.create_draft_impl(link, accessible_inboxes, input)
            .await
    }

    async fn save_draft_for_user(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        link_id: Option<uuid::Uuid>,
        input: CreateDraftInput,
    ) -> Result<crate::domain::models::SavedUserDraft, EmailErr> {
        self.save_draft_for_user_impl(macro_id, link_id, input)
            .await
    }

    async fn delete_draft_for_user(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        draft_id: uuid::Uuid,

        expected_generation: i32,
    ) -> Result<crate::domain::models::DeletedUserDraft, EmailErr> {
        self.delete_draft_for_user_impl(macro_id, draft_id, expected_generation)
            .await
    }

    async fn send_message_for_user(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        link_id: Option<Uuid>,
        input: CreateDraftInput,
    ) -> Result<CreatedDraft, EmailErr> {
        self.send_message_for_user_impl(macro_id, link_id, input)
            .await
    }

    async fn send_message(
        &self,
        link: &Link,
        accessible_inboxes: &[Link],
        input: CreateDraftInput,
    ) -> Result<CreatedDraft, EmailErr> {
        self.send_message_impl(link, accessible_inboxes, input)
            .await
    }

    async fn list_labels(&self, link: &Link) -> Result<Vec<LinkLabel>, EmailErr> {
        self.email_repo
            .list_labels_by_link_id(link.id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))
    }

    async fn update_thread_labels(
        &self,
        link: &Link,
        thread_id: Uuid,
        label_id: Uuid,
        add: bool,
    ) -> Result<UpdateThreadLabelsResult, EmailErr> {
        self.update_thread_labels_impl(link, thread_id, label_id, add)
            .await
    }

    async fn thread_mailbox_operations(
        &self,
        actor: MacroUserIdStr<'static>,
        thread: Uuid,
    ) -> Result<Vec<crate::domain::models::mailbox_action::MailboxOperation>, EmailErr> {
        let link = self
            .email_repo
            .owned_link_for_thread(thread, actor)
            .await
            .map_err(|e| EmailErr::RepoErr(anyhow::Error::from(e)))?
            .ok_or(EmailErr::ThreadNotFound)?;
        self.email_repo
            .thread_mailbox_operations(link.id, thread)
            .await
            .map_err(|e| EmailErr::RepoErr(anyhow::Error::from(e)))
    }

    async fn change_thread_mailbox_state(
        &self,
        macro_id: MacroUserIdStr<'static>,
        thread_id: Uuid,
        action: crate::domain::models::mailbox_action::MailboxAction,
    ) -> Result<usize, EmailErr> {
        self.change_thread_mailbox_state_impl(macro_id, thread_id, action)
            .await
    }

    async fn mark_thread_seen(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.mark_thread_seen_impl(macro_id, thread_id)
            .await
            .map(|_| ())
    }

    async fn set_thread_archived(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> Result<(), EmailErr> {
        self.set_thread_archived_impl(macro_id, thread_id, archived)
            .await
            .map(|_| ())
    }

    async fn set_threads_archived(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
        archived: bool,
    ) -> Result<crate::domain::models::SetThreadsArchivedResult, EmailErr> {
        self.set_threads_archived_impl(macro_id, thread_ids, archived)
            .await
    }

    async fn mark_thread_unread(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<(), EmailErr> {
        self.mark_thread_unread_impl(macro_id, thread_id)
            .await
            .map(|_| ())
    }

    async fn update_thread_labels_for_user(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_id: Uuid,
        label_id: Uuid,
        add: bool,
    ) -> Result<UpdateThreadLabelsResult, EmailErr> {
        self.update_thread_labels_for_user_impl(macro_id, thread_id, label_id, add)
            .await
    }

    async fn update_thread_project(
        &self,
        thread_receipt: EntityAccessReceipt<EditAccessLevel>,
        project_receipt: Option<EntityAccessReceipt<EditAccessLevel>>,
    ) -> Result<Option<String>, EmailErr> {
        let is_owner = matches!(
            thread_receipt.entity_permission(),
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner
            }
        );

        if !is_owner {
            return Err(EmailErr::Unauthorized);
        }

        let thread_id = Uuid::parse_str(&thread_receipt.entity().entity_id)
            .map_err(|e| EmailErr::RepoErr(anyhow::anyhow!("invalid thread id: {}", e)))?;

        let project_id = project_receipt
            .as_ref()
            .map(|r| r.entity().entity_id.as_str());

        let old_project_id = self
            .email_repo
            .get_thread_project_id(thread_id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))?;

        let updated = self
            .email_repo
            .update_thread_project(thread_id, project_id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))?;

        if !updated {
            return Err(EmailErr::ThreadNotFound);
        }

        // Sync denormalized entity_access rows for the containing project.
        // Best-effort: the project assignment itself already succeeded.
        if old_project_id.as_deref() != project_id {
            for affected_project_id in changed_project_ids(old_project_id.as_deref(), project_id) {
                let _ = self
                    .email_repo
                    .touch_project_updated_at(affected_project_id)
                    .await
                    .map_err(anyhow::Error::from)
                    .inspect_err(|error| {
                        tracing::error!(
                            error=?error,
                            project_id=affected_project_id,
                            "unable to update project modified date"
                        );
                    });
            }

            if let Some(old) = old_project_id
                .as_deref()
                .and_then(|p| Uuid::parse_str(p).ok())
            {
                let _ = self
                    .entity_access_management_service
                    .remove_entity_from_project(&thread_id, EntityType::EmailThread, &old)
                    .await
                    .inspect_err(
                        |e| tracing::error!(error=?e, project_id=%old, "unable to remove thread project access"),
                    );
            }
            if let Some(new) = project_id.and_then(|p| Uuid::parse_str(p).ok()) {
                let _ = self
                    .entity_access_management_service
                    .add_entity_to_project(&thread_id, EntityType::EmailThread, &new)
                    .await
                    .inspect_err(
                        |e| tracing::error!(error=?e, project_id=%new, "unable to add thread project access"),
                    );
            }

            // Best-effort: emit only when the acting user and the thread's
            // link both resolve (the receipt is authenticated on this route).
            match thread_receipt.get_authenticated_user() {
                Ok(actor) => match self
                    .email_repo
                    .owned_link_for_thread(thread_id, actor.clone())
                    .await
                {
                    Ok(Some(link)) => {
                        self.publish_email_event(&EmailMacroEvent::thread_project_changed(
                            ThreadProjectChangedMetadata {
                                link_id: link.id,
                                owner: link.macro_id.clone(),
                                actor: actor.clone(),
                                thread_id,
                                previous_project_id: old_project_id.clone(),
                                project_id: project_id.map(|p| p.to_string()),
                            },
                        ));
                    }
                    Ok(None) => tracing::warn!(
                        %thread_id,
                        "skipping thread_project_changed event: no owned link resolved for actor"
                    ),
                    Err(e) => {
                        let e = anyhow::Error::from(e);
                        tracing::warn!(
                            error=?e,
                            %thread_id,
                            "skipping thread_project_changed event: link lookup failed"
                        );
                    }
                },
                Err(_) => tracing::debug!(
                    %thread_id,
                    "skipping thread_project_changed event: receipt has no authenticated user"
                ),
            }
        }

        Ok(old_project_id)
    }

    async fn upsert_email_filter(
        &self,
        link: &Link,
        input: UpsertEmailFilterInput,
    ) -> Result<EmailFilterWrite<EmailFilter>, EmailErr> {
        let validated = Self::validate_email_filter_input(input)?;

        let change = self
            .email_repo
            .upsert_email_filter(link.id, validated)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))?;

        self.publish_sender_filter_changes(link, &change);
        Ok(EmailFilterWrite {
            result: change.result,
            push_was_capped: change.truncated,
        })
    }

    #[tracing::instrument(skip(self, link, actor, sender_email), fields(link_id = %link.id), err)]
    async fn set_sender_policy(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: &Link,
        sender_email: &str,
        policy: SenderPolicy,
    ) -> Result<(), EmailErr> {
        let sender = Self::validate_sender_address(sender_email)?;
        let blocked = matches!(policy, SenderPolicy::Block);
        let important = match policy {
            SenderPolicy::Signal => Some(true),
            SenderPolicy::Noise => Some(false),
            SenderPolicy::Block => None,
        };
        self.email_repo
            .commit_sender_policy(actor, link.id, &sender, blocked, important)
            .await
    }

    async fn delete_email_filter(
        &self,
        link: &Link,
        filter_id: Uuid,
    ) -> Result<EmailFilterWrite<bool>, EmailErr> {
        let change = self
            .email_repo
            .delete_email_filter(filter_id, link.id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))?;

        self.publish_sender_filter_changes(link, &change);
        Ok(EmailFilterWrite {
            result: change.result,
            push_was_capped: change.truncated,
        })
    }

    async fn list_email_filters(&self, link: &Link) -> Result<Vec<EmailFilter>, EmailErr> {
        self.email_repo
            .list_email_filters(link.id)
            .await
            .map_err(|e| EmailErr::RepoErr(e.into()))
    }
}

impl<T, U, E, CS, Eam, B> EmailThreadMetadataService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    async fn get_email_thread_metadata(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, EmailThreadMetadata>, EmailErr> {
        self.get_email_thread_metadata_impl(receipts).await
    }
}

impl<T, U, E, CS, Eam, B> EmailThreadMailProjectionService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    async fn get_email_thread_mail_projections(
        &self,
        viewer: macro_user_id::user_id::MacroUserIdStr<'static>,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, EmailThreadMailProjection>, EmailErr> {
        self.get_email_thread_mail_projections_impl(viewer, receipts)
            .await
    }
}

impl<T, U, E, CS, Eam, B> EmailThreadPreviewService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    async fn get_email_thread_previews_by_receipts(
        &self,
        viewer: macro_user_id::user_id::MacroUserIdStr<'static>,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<Vec<EnrichedEmailThreadPreview>, EmailErr> {
        self.get_email_thread_previews_by_receipts_impl(viewer, receipts)
            .await
    }

    async fn get_owned_email_thread_preview(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<Option<EnrichedEmailThreadPreview>, EmailErr> {
        self.get_owned_email_thread_preview_impl(macro_id, thread_id)
            .await
    }
}

impl<T, U, E, CS, Eam, B> EmailContentService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    async fn get_latest_messages_parsed(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, ParsedMessage>, EmailErr> {
        self.get_latest_messages_parsed_impl(receipts).await
    }

    async fn get_latest_messages_full(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, crate::domain::models::Message>, EmailErr> {
        self.get_latest_messages_full_impl(receipts).await
    }

    async fn get_messages_parsed(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<Vec<ParsedMessage>>, EmailErr> {
        let request = crate::domain::ports::MessagePageRequest {
            receipt,
            offset,
            limit,
        };
        single_page(self.get_message_pages_parsed(vec![request]).await)
    }

    async fn get_messages_full(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<Vec<crate::domain::models::Message>>, EmailErr> {
        let request = crate::domain::ports::MessagePageRequest {
            receipt,
            offset,
            limit,
        };
        single_page(self.get_message_pages_full(vec![request]).await)
    }

    async fn get_message_pages_parsed(
        &self,
        requests: Vec<crate::domain::ports::MessagePageRequest>,
    ) -> Vec<crate::domain::ports::ThreadPageLoad<Vec<ParsedMessage>>> {
        self.thread_pages_parsed(requests)
            .await
            .into_iter()
            .map(|load| load.map(|thread| thread.messages))
            .collect()
    }

    async fn get_message_pages_full(
        &self,
        requests: Vec<crate::domain::ports::MessagePageRequest>,
    ) -> Vec<crate::domain::ports::ThreadPageLoad<Vec<crate::domain::models::Message>>> {
        self.thread_pages_full(requests)
            .await
            .into_iter()
            .map(|load| load.map(|thread| thread.messages))
            .collect()
    }
}

/// The one page a single-request batch returns. Any other count is a
/// failure, never a missing thread.
pub(crate) fn single_page<T>(
    loads: Vec<crate::domain::ports::ThreadPageLoad<T>>,
) -> Result<Option<T>, EmailErr> {
    let count = loads.len();
    let mut loads = loads.into_iter();
    match (loads.next(), loads.next()) {
        (Some(load), None) => load.into_result(),
        _ => {
            tracing::error!(count, "a one-page batch returned another number of pages");
            Err(EmailErr::RepoErr(anyhow::anyhow!(
                "a one-page batch returned {count} pages"
            )))
        }
    }
}
