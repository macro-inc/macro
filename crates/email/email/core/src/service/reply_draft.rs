//! The create-only save behind Draft reply: a reply draft Macro wrote, saved in
//! the person's own inbox only when the message it answers has none, through
//! the same preparation as any draft save.
use super::EmailServiceImpl;
use super::draft::apply_reply_target;
use crate::draft_reply::{
    MacroDraftInsert, MacroDraftOrigin, MacroReplyDraft, ReplyAddress, ReplyDraftSaver,
    SaveReplyDraftError, SavedReplyDraft,
};
use crate::events::EmailMacroEvent;
use crate::models::{ContactInfo, CreateDraftInput, EmailErr};
use crate::ports::{EmailMessageEnqueuer, EmailRepo};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use crm_core::service::CrmService;
use entity_access_management_core::ports::EntityAccessManagementService;
use frecency_core::ports::FrecencyQueryService;
use macro_event_broker_core::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;

fn contacts(addresses: Vec<ReplyAddress>) -> Vec<ContactInfo> {
    addresses
        .into_iter()
        .map(|address| ContactInfo {
            email: address.email,
            name: address.name,
            photo_url: None,
        })
        .collect()
}

fn internal(error: impl std::fmt::Debug) -> SaveReplyDraftError {
    SaveReplyDraftError::Internal(rootcause::report!("{error:?}"))
}

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    #[tracing::instrument(
        name = "email.draft_reply.save",
        skip_all,
        err,
        fields(link_id = %draft.link_id, replying_to_id = %draft.replying_to_id)
    )]
    pub(crate) async fn save_macro_reply_draft(
        &self,
        owner: &MacroUserIdStr<'static>,
        draft: MacroReplyDraft,
    ) -> Result<SavedReplyDraft, SaveReplyDraftError> {
        let inboxes = self
            .email_repo
            .inboxes_for_macro_id(owner.clone())
            .await
            .map_err(|error| internal(anyhow::Error::from(error)))?;
        // One of the person's own inboxes (direct or attached via
        // macro_user_links); `inboxes_for_macro_id` excludes shares and other
        // people's inboxes.
        let link = inboxes
            .iter()
            .find(|link| link.id == draft.link_id)
            .ok_or_else(|| internal(EmailErr::InboxNotFound))?
            .clone();

        let mut input = CreateDraftInput {
            frozen_signature_html: None,
            draft_generation: 0,
            sender_email: None,
            db_id: None,
            provider_id: None,
            replying_to_id: Some(draft.replying_to_id),
            provider_thread_id: None,
            thread_db_id: None,
            subject: draft.subject,
            to: contacts(draft.to),
            cc: contacts(draft.cc),
            bcc: Vec::new(),
            body_text: Some(draft.body_text),
            body_html: Some(URL_SAFE_NO_PAD.encode(draft.body_html)),
            body_macro: None,
            body_markdown: None,
            headers_json: None,
            send_time: None,
            include_signature: None,
            actor: Some(owner.clone()),
            draft_client_binding: None,
            thread_client_binding: None,
        };
        let target = self
            .authorized_reply_target(&input, &[link.id])
            .await
            .map_err(internal)?
            .ok_or_else(|| internal(EmailErr::MessageNotFound(draft.replying_to_id)))?;
        apply_reply_target(link.id, &mut input, &target);
        let (resolved, contacts, new_thread, _) = self
            .prepare_message(&link, &inboxes, input, true, false)
            .await
            .map_err(internal)?;

        let origin = MacroDraftOrigin {
            replying_to_id: target.db_id,
            user_id: owner.as_ref().to_owned(),
            trigger: draft.trigger,
            model: draft.model,
        };
        let inserted = self
            .email_repo
            .insert_macro_reply_draft(&resolved, &contacts, link.id, new_thread, &origin)
            .await
            .map_err(internal)?;
        match inserted {
            MacroDraftInsert::Inserted(settled) => {
                // A saved draft publishes nothing of its own: ask for the
                // thread update Soup sends lists and open threads.
                self.publish_email_event(&EmailMacroEvent::thread_reindex_requested(
                    link.id,
                    link.macro_id.clone(),
                    settled.thread_db_id,
                ));
                Ok(SavedReplyDraft {
                    draft_id: settled.message_db_id,
                    thread_id: settled.thread_db_id,
                })
            }
            MacroDraftInsert::Existing(draft_id) => Err(SaveReplyDraftError::DraftExists(draft_id)),
            MacroDraftInsert::ThreadHasDraft => Err(SaveReplyDraftError::ThreadHasDraft),
            MacroDraftInsert::Rejected => Err(internal("the reply draft write was refused")),
        }
    }
}

impl<T, U, E, CS, Eam, B> ReplyDraftSaver for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: EmailMessageEnqueuer,
    CS: CrmService,
    Eam: EntityAccessManagementService,
    B: MacroEventBroker,
    anyhow::Error: From<T::Err>,
{
    async fn save_reply_draft(
        &self,
        owner: &MacroUserIdStr<'static>,
        draft: MacroReplyDraft,
    ) -> Result<SavedReplyDraft, SaveReplyDraftError> {
        self.save_macro_reply_draft(owner, draft).await
    }
}
