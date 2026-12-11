#[cfg(test)]
mod test;

use super::*;
use crate::outbound::inbox_source::inbox_source;
use crate::util::upload_attachment::{
    UploadAttachmentContext, UploadAttachmentError, upload_attachment,
};
use email_types::api::refresh::{BackfillStatus, RefreshEmailEvent};
use email_types::service::{backfill::*, link::Link};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashSet;
use {
    contacts_core::models::messages::ContactConnection, contacts_core::ports::ContactListIngress,
    contacts_core::ports::ContactsIngress,
};
use {
    crm_core::email_policy::EmailPolicyGeneration,
    crm_core::email_policy_work::EmailHistoryAuthority,
    crm_core::email_policy_work::EmailPolicyHistoryContact,
    crm_core::email_policy_work::EmailPolicyHistoryPage,
    crm_core::email_policy_work::EmailPolicyWorkRequest,
    crm_core::email_policy_work::EmailPolicyWorkService,
    crm_core::email_privacy::EmailContributionMailbox, crm_core::model::CrmError,
    crm_core::model::DepopulateContactOutcome, crm_core::service::CrmService,
};
use {
    macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEvent,
    macro_event_broker_core::MacroEventBroker,
};

impl BackfillEffects for BackfillWorkerEffects {
    async fn delete_job_progress(&self, job: Uuid) {
        let _ = self.redis_client.delete_backfill_job_progress(job).await;
    }
    async fn delete_thread_progress(&self, job: Uuid, thread: &str) {
        let _ = self
            .redis_client
            .delete_backfill_thread_progress(job, thread)
            .await;
    }
    async fn upload(
        &self,
        link: &Link,
        p: &BackfillAttachmentPayload,
    ) -> Result<(), BackfillUploadError> {
        let ctx = self;
        let ctx_upload = UploadAttachmentContext {
            db: &ctx.db,
            email_api: &ctx.email_api,
            dss_client: &ctx.dss_client,
            sfs_client: &ctx.sfs_client,
            system_properties_service: &ctx.system_properties_service,
            link,
        };

        let attachment_args = p.metadata.clone();
        upload_attachment(ctx_upload, &attachment_args)
            .await
            .map(|_| ())
            .map_err(|e| match e {
                UploadAttachmentError::AttachmentDeleted => BackfillUploadError::Deleted,
                UploadAttachmentError::RateLimited(error) => {
                    BackfillUploadError::RateLimited(error)
                }
                error => BackfillUploadError::Failed(anyhow::Error::new(error)),
            })
    }
    async fn connect(
        &self,
        link: &Link,
        recipients: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), rootcause::Report> {
        // The legacy message pairs the owner with one recipient at a time, so
        // the recipients are not connected to each other.
        for recipient in &recipients {
            self.contacts_ingress
                .enqueue_contacts(HashSet::from([link.macro_id.clone(), recipient.clone()]))
                .await?;
        }
        self.contacts_ingress
            .record_inbox_contacts(inbox_source(link), recipients)
            .await
    }
    async fn notify_failed(&self, link: &Link) {
        crate::pubsub::util::cg_refresh_email(
            &self.connection_gateway_client,
            link.macro_id.as_ref(),
            RefreshEmailEvent::Backfill {
                link_id: link.id,
                status: BackfillStatus::Failed,
            },
        )
        .await;
    }
}

impl BackfillWritePermit for crate::util::redis::backfill_write_slots::BackfillWriteSlot {
    async fn hold<F: Future + Send>(self, work: F) -> F::Output
    where
        F::Output: Send,
    {
        self.hold(work).await
    }
}

impl MacroEventBroker for BackfillWorkerEffects {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.macro_event_broker.send_event(event)
    }
}

fn policy_request(payload: &PopulateCrmPolicyPayload) -> EmailPolicyWorkRequest {
    EmailPolicyWorkRequest {
        team_id: payload.team_id,
        user_id: payload.macro_id.to_string(),
        link_id: payload.link_id,
        work_id: payload.work_id,
        generation: EmailPolicyGeneration {
            consent_incarnation: payload.consent_incarnation,
            policy_version: payload.policy_version,
        },
    }
}

impl BackfillCrm for BackfillWorkerCrm {
    async fn populate_contact_without_hints(
        &self,
        team: &Uuid,
        link: &Link,
        contact: &PopulateCrmContactPayload,
    ) -> Result<(), CrmError> {
        self.0
            .populate_contact_without_hints(
                team,
                &link.id,
                link.email_address.0.as_ref(),
                &contact.contact_email,
                contact.contact_name.as_deref(),
            )
            .await
    }

    async fn policy_history_page(
        &self,
        payload: &PopulateCrmPolicyPayload,
    ) -> Result<Option<EmailPolicyHistoryPage>, CrmError> {
        self.0.history_page(&policy_request(payload)).await
    }
    async fn populate_policy_contact(
        &self,
        payload: &PopulateCrmPolicyPayload,
        page: &EmailPolicyHistoryPage,
        contact: &EmailPolicyHistoryContact,
    ) -> Result<(), CrmError> {
        let request = policy_request(payload);
        self.0
            .populate_history_contact(
                request.team_id,
                request.link_id,
                &page.mailbox.email_address,
                &contact.address,
                contact.name.as_deref(),
                EmailHistoryAuthority::Policy(request.generation),
                !page.cursor.received_pass,
            )
            .await
    }
    async fn finish_policy_history_page(
        &self,
        payload: &PopulateCrmPolicyPayload,
        page: &EmailPolicyHistoryPage,
    ) -> Result<(), CrmError> {
        self.0
            .finish_history_page(&policy_request(payload), page)
            .await
    }
    async fn get_team_id_for_user(&self, user: &str) -> Result<Option<Uuid>, CrmError> {
        self.0.get_team_id_for_user(user).await
    }
    async fn get_team_ids_for_link(
        &self,
        link: &Uuid,
        owner: &str,
        active_only: bool,
    ) -> Result<Vec<Uuid>, CrmError> {
        self.0.get_team_ids_for_link(link, owner, active_only).await
    }
    async fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        team: &Uuid,
    ) -> Result<Vec<(Uuid, i64)>, CrmError> {
        self.0.revoke_orphaned_shared_inboxes_in_team(team).await
    }
    async fn depopulate_orphaned_link_in_team(
        &self,
        team: &Uuid,
        link: &Uuid,
        token: i64,
    ) -> Result<(), CrmError> {
        self.0
            .depopulate_orphaned_link_in_team(team, link, token)
            .await
    }
    async fn depopulate_departed_member_link_in_team(
        &self,
        team: &Uuid,
        departed_user_id: &str,
        link: &Uuid,
    ) -> Result<(), CrmError> {
        self.0
            .depopulate_departed_member_link_in_team(team, departed_user_id, link)
            .await
    }
    async fn contribution_mailbox(
        &self,
        team: Uuid,
        user: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        self.0.legacy_history_mailbox(team, user).await
    }
    async fn populate_contact(
        &self,
        team: &Uuid,
        link: &Link,
        p: &PopulateCrmContactPayload,
    ) -> Result<(), CrmError> {
        if !p.live_mail {
            return self
                .0
                .populate_history_contact(
                    *team,
                    link.id,
                    link.email_address.0.as_ref(),
                    &p.contact_email,
                    p.contact_name.as_deref(),
                    EmailHistoryAuthority::Legacy,
                    false,
                )
                .await;
        }
        self.0
            .populate_contact(
                team,
                &link.id,
                link.email_address.0.as_ref(),
                &p.contact_email,
                p.contact_name.as_deref(),
                p.first_at,
                p.last_at,
                p.is_sent,
            )
            .await
    }
    async fn depopulate_contact(
        &self,
        team: &Uuid,
        link: &Uuid,
        email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        self.0.depopulate_contact(team, link, email).await
    }
    async fn depopulate_link_in_team(&self, team: &Uuid, link: &Uuid) -> Result<(), CrmError> {
        self.0.depopulate_link_in_team(team, link).await
    }
}

impl email_core::mailbox::inbox_sync::InboxSyncPreparation for BackfillWorkerEffects {
    fn prepare_message<'a>(
        &'a self,
        message: &'a mut email_types::service::message::Message,
    ) -> BoxFuture<'a, ()> {
        Box::pin(crate::util::process_pre_insert::process_message_pre_insert(
            message,
        ))
    }
    fn prepare_threads<'a>(
        &'a self,
        threads: &'a mut Vec<email_types::service::thread::Thread>,
    ) -> BoxFuture<'a, ()> {
        Box::pin(crate::util::process_pre_insert::process_threads_pre_insert(
            threads,
        ))
    }
    fn save_invitations<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
        message: Uuid,
        parts: &'a [email_api_client_core::models::CalendarPart],
    ) -> BoxFuture<'a, ()> {
        Box::pin(crate::outbound::invitation_extraction::save_discovered(
            &self.invitation_extractor,
            link,
            provider,
            message,
            parts,
        ))
    }
}
impl BackfillImportEffects for BackfillWorkerEffects {
    type WritePermit = crate::util::redis::backfill_write_slots::BackfillWriteSlot;
    async fn add_total_threads(&self, job: Uuid, count: i32) -> anyhow::Result<()> {
        self.redis_client.add_to_total_threads(job, count).await
    }
    async fn delete_listing_progress(&self, job: Uuid) -> anyhow::Result<()> {
        self.redis_client.delete_backfill_job_progress(job).await
    }
    async fn acquire_write(&self) -> anyhow::Result<Option<Self::WritePermit>> {
        self.redis_client
            .acquire_backfill_write_slot()
            .await
            .map_err(anyhow::Error::new)
    }
    async fn claim_unlisted_labels_report(&self, job: Uuid) -> anyhow::Result<bool> {
        self.redis_client.claim_unlisted_labels_report(job).await
    }
}

impl BackfillLifecycleEffects for BackfillWorkerEffects {
    async fn sync_contacts(&self, link: &Link) -> anyhow::Result<()> {
        Box::pin(crate::util::sync_contacts::sync_contacts(
            link,
            &self.db,
            &self.email_api,
            &self.sqs_client,
            &self.macro_event_broker,
            &*self.contacts_ingress,
        ))
        .await
    }
    async fn init_progress(&self, job: Uuid, total: i32) -> anyhow::Result<()> {
        self.redis_client
            .init_backfill_job_progress(job, total)
            .await
    }
    async fn increment_threads(&self, job: Uuid) -> anyhow::Result<BackfillProgress> {
        let progress = self.redis_client.incr_completed_threads(job).await?;
        Ok(BackfillProgress {
            completed_threads: progress.completed_threads,
            total_threads: progress.total_threads,
            job_complete: progress.job_complete,
        })
    }
    async fn increment_messages(&self, job: Uuid, thread: &str) -> anyhow::Result<bool> {
        self.redis_client.incr_completed_messages(job, thread).await
    }
    async fn refresh_progress(
        &self,
        owner: &MacroUserIdStr<'static>,
        link_id: Uuid,
        progress: BackfillProgress,
    ) {
        crate::pubsub::util::cg_refresh_email(
            &self.connection_gateway_client,
            owner.as_ref(),
            RefreshEmailEvent::BackfillProgress {
                link_id,
                status: if progress.job_complete {
                    BackfillStatus::Complete
                } else {
                    BackfillStatus::Progress
                },
                completed_threads: progress.completed_threads,
                total_threads: progress.total_threads,
            },
        )
        .await;
    }
    async fn connect_contacts(
        &self,
        link: &Link,
        contacts: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), rootcause::Report> {
        self.contacts_ingress
            .enqueue_contact_connections(
                contacts
                    .iter()
                    .map(|contact| ContactConnection::new(link.macro_id.clone(), contact.clone()))
                    .collect(),
            )
            .await?;
        self.contacts_ingress
            .record_inbox_contacts(inbox_source(link), contacts)
            .await
    }
}
