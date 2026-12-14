//! Durable downstream projection and live-mail notification policy.

use super::new_mail::notifies_as_new_mail;
use super::retry::message_retry;
use super::telemetry::{
    claim_failed, elapsed_ms, record_deferred, record_done, record_failed,
    record_projection_abandoned, span_int,
};
use super::{MailboxError, MailboxKey, MessageRetry, UNFINISHED_CLAIM_LIMIT};
use crate::events::*;
use crate::models::calendar_invitation::CalendarInvitation;
use crate::models::label::LabelsGained;
use email_api_client_core::models::{CalendarPart, EmailApiError};
use email_types::service::{
    link::{Link, UserProvider},
    message::Message,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, future::Future, time::Instant};
use tracing::{Instrument, Span};
use uuid::Uuid;

#[cfg(test)]
mod test;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectionEvent {
    LinkChanged,
    /// The inbox's stored label catalog gained or lost a label outside
    /// Macro, so the readers of the catalog read it again.
    LabelCatalogChanged {
        #[serde(default)]
        traceparent: Option<String>,
    },
    ImportCompleted,
    AttachmentRecheck {
        message_id: Uuid,
        #[serde(default)]
        thread_id: Option<Uuid>,
    },
    ReauthorizationRequired,
    ContactsChanged {
        thread_ids: Vec<Uuid>,
        self_photo: bool,
    },
    /// Addresses the owner saved in the inbox's address book, added or
    /// changed in one committed page. They join the owner's contacts.
    AddressBookContacts {
        emails: Vec<String>,
    },
    Message {
        #[serde(default)]
        agent_correlation_id: Option<Uuid>,
        #[serde(default)]
        actor: Option<MacroUserIdStr<'static>>,
        message_id: Uuid,
        thread_id: Uuid,
        provider_id: String,
        is_import: bool,
        is_new: bool,
        #[serde(default)]
        is_new_thread: bool,
        was_draft: bool,
        is_draft: bool,
        is_sent: bool,
        #[serde(default)]
        version: Option<String>,
        calendar_parts: Vec<CalendarPart>,
        #[serde(default)]
        labels_gained: Option<LabelsGained>,
        #[serde(default)]
        traceparent: Option<String>,
    },
    Absent {
        message_id: Uuid,
        thread_id: Uuid,
    },
    Organization {
        #[serde(default)]
        agent_correlation_id: Option<Uuid>,
        thread_id: Uuid,
        #[serde(default)]
        actor: Option<MacroUserIdStr<'static>>,
        #[serde(default)]
        action: Option<crate::models::mailbox_action::MailboxAction>,
        /// Routine whose run wrote the action, from its signed token.
        #[serde(default)]
        routine_id: Option<Uuid>,
        #[serde(default)]
        labels_gained: Option<LabelsGained>,
        #[serde(default)]
        traceparent: Option<String>,
    },
    LinkConnected {
        actor_id: String,
        is_new: bool,
    },
}

impl ProjectionEvent {
    pub fn entity_key(&self) -> String {
        match self {
            Self::Message { thread_id, .. }
            | Self::Absent { thread_id, .. }
            | Self::Organization { thread_id, .. } => thread_id.to_string(),
            Self::AttachmentRecheck {
                message_id,
                thread_id,
            } => thread_id.unwrap_or(*message_id).to_string(),
            event => event.kind().to_owned(),
        }
    }

    fn agent_correlation_id(&self) -> Option<Uuid> {
        match self {
            Self::Message {
                agent_correlation_id,
                ..
            }
            | Self::Organization {
                agent_correlation_id,
                ..
            } => *agent_correlation_id,
            _ => None,
        }
    }

    fn routine_id(&self) -> Option<Uuid> {
        match self {
            Self::Organization { routine_id, .. } => *routine_id,
            _ => None,
        }
    }

    /// The trace of the read or request that wrote this event.
    fn traceparent(&self) -> Option<&str> {
        match self {
            Self::Message { traceparent, .. }
            | Self::Organization { traceparent, .. }
            | Self::LabelCatalogChanged { traceparent } => traceparent.as_deref(),
            _ => None,
        }
    }
}

pub struct ProjectionLease {
    pub id: Uuid,
    pub lease_id: Uuid,
    pub mailbox: MailboxKey,
    pub event: ProjectionEvent,
    pub from_current_generation: bool,
    /// Claims of this event so far, including this one.
    pub attempts: i32,
    /// Claims in a row before this one that ended without recording an
    /// outcome: their worker stopped while it held the lease.
    pub unfinished_claims: i32,
}

#[derive(strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum ProjectionClaim {
    Acquired(Box<ProjectionLease>),
    Progress,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionTick {
    Projected,
    Progress,
    Idle,
}

pub struct ProjectedMessage {
    pub message: Message,
    pub in_inbox: bool,
    pub in_trash: bool,
    pub in_junk: bool,
    pub is_present: bool,
    pub thread_inbox_visible: bool,
    pub is_signal: bool,
    pub version: Option<String>,
    /// The provider still holds the message as a draft (its stored mailbox
    /// state). While Macro has queued a send, its own row is no longer a draft
    /// but the provider's still is, until the provider sends it.
    pub provider_is_draft: bool,
}

pub struct ProjectionContext {
    pub link: Link,
    pub message: Option<ProjectedMessage>,
    pub viewers: HashSet<MacroUserIdStr<'static>>,
}

pub struct MailboxNotification {
    pub id: Uuid,
    pub recipients: HashSet<MacroUserIdStr<'static>>,
    pub sender: Option<String>,
    pub sender_id: Option<MacroUserIdStr<'static>>,
    pub to_email: String,
    pub subject: String,
    pub snippet: String,
    pub thread_id: Uuid,
    pub signal: bool,
    pub push: bool,
}

pub struct CorrespondenceContact {
    pub email: String,
    pub name: Option<String>,
    pub at: chrono::DateTime<chrono::Utc>,
}

pub struct CorrespondenceProjection {
    pub link_id: Uuid,
    pub owner: MacroUserIdStr<'static>,
    /// The inbox's provider, which names the contacts list its people join.
    pub provider: UserProvider,
    pub is_sent: bool,
    pub contacts: Vec<CorrespondenceContact>,
    pub connections: Vec<MacroUserIdStr<'static>>,
}

pub trait MailboxProjectionRepository: Send + Sync + 'static {
    fn renew_projection(
        &self,
        lease: &ProjectionLease,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn claim_projection(
        &self,
        lease_id: Uuid,
    ) -> impl Future<Output = Result<ProjectionClaim, MailboxError>> + Send;
    fn projection_context(
        &self,
        lease: &ProjectionLease,
    ) -> impl Future<Output = Result<Option<ProjectionContext>, MailboxError>> + Send;
    /// Deletes an event that was delivered (`None`) or given up
    /// (`MessageRetry::Abandon`), or makes it due again after the retry's
    /// delay, giving the claim back to `attempts` when the failure is not
    /// counted. Giving up an event this lease no longer holds is `Stale`, so
    /// only the worker that deleted it logs the abandonment.
    fn finish_projection(
        &self,
        lease: &ProjectionLease,
        retry: Option<MessageRetry>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
}

/// Effects are idempotent or carry a stable identity. Imports hydrate content
/// without generating new-message notifications for historical correspondence.
pub trait MailboxProjectionEffects: Send + Sync + 'static {
    fn reauthorization(
        &self,
        _id: Uuid,
        _context: &ProjectionContext,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send {
        async { Ok(()) }
    }
    fn photo_refresh(
        &self,
        link_id: Uuid,
        viewers: &HashSet<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send {
        self.refresh(link_id, viewers)
    }
    fn publish(
        &self,
        event: EmailMacroEvent,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn refresh(
        &self,
        link_id: Uuid,
        viewers: &HashSet<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn import_completed(
        &self,
        link_id: Uuid,
        viewers: &HashSet<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn label_catalog_changed(
        &self,
        link_id: Uuid,
        viewers: &HashSet<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn notify(
        &self,
        notification: MailboxNotification,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn contacts(
        &self,
        correspondence: CorrespondenceProjection,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn attachments(
        &self,
        mailbox: MailboxKey,
        context: &ProjectionContext,
        is_import: bool,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    fn invitations(
        &self,
        message_id: Uuid,
        invitations: &[CalendarInvitation],
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
}

/// Download under an already resolved worker or authorized request binding.
pub trait MailboxAttachmentAccess: Send + Sync + 'static {
    fn download(
        &self,
        provider: email_types::service::link::UserProvider,
        mailbox: MailboxKey,
        message_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<Vec<u8>, MailboxError>> + Send;
}

/// Counted failures after which an attachment the provider refuses outright
/// (gone, forbidden, malformed), or whose data the database refuses, is
/// abandoned.
const PERMANENT_ATTACHMENT_FAILURES: i16 = 3;

/// Counted failures after which an attachment that keeps failing for any
/// other reason is abandoned. At the projection's backoff (`message_retry`'s)
/// that is about a day of one event's retries.
const ATTACHMENT_FAILURES: i16 = 50;

/// How many counted failures abandon an attachment whose download or upload
/// failed with `error`, or `None` when the failure is not counted against it.
/// An abandoned attachment is no longer stored: it reads as one that cannot be
/// fetched, and opening it still tries.
///
/// As for a message (`message_retry`), throttling and credential failures
/// belong to the mailbox, and a lost lease or a lock timeout to the worker, so
/// they are not counted. Unlike a message read, a transient download failure
/// is: Graph can cut the same attachment's download every time while the
/// mailbox's other reads succeed, and the message it belongs to is already
/// stored.
pub fn attachment_failure_limit(error: &MailboxError) -> Option<i16> {
    match error {
        MailboxError::Provider(
            EmailApiError::RateLimited { .. }
            | EmailApiError::CredentialsUnavailable { .. }
            | EmailApiError::AuthRequired,
        )
        | MailboxError::Stale => None,
        _ if error.is_lock_timeout() => None,
        MailboxError::Provider(
            EmailApiError::Permanent { .. } | EmailApiError::Forbidden | EmailApiError::NotFound,
        )
        | MailboxError::Unstorable(_) => Some(PERMANENT_ATTACHMENT_FAILURES),
        _ => Some(ATTACHMENT_FAILURES),
    }
}

pub struct MailboxProjectionService<R, E> {
    repo: R,
    effects: E,
}
impl<R, E> MailboxProjectionService<R, E> {
    pub fn new(repo: R, effects: E) -> Self {
        Self { repo, effects }
    }
}
impl<R: MailboxProjectionRepository, E: MailboxProjectionEffects> MailboxProjectionService<R, E> {
    pub async fn project_once(&self) -> Result<ProjectionTick, MailboxError> {
        let lease = match self
            .repo
            .claim_projection(macro_uuid::generate_uuid_v7())
            .await
            .map_err(|error| claim_failed("project", error))?
        {
            ProjectionClaim::Acquired(lease) => lease,
            ProjectionClaim::Progress => return Ok(ProjectionTick::Progress),
            ProjectionClaim::Idle => return Ok(ProjectionTick::Idle),
        };
        let span = tracing::info_span!(
            "outlook.sync.project",
            mailbox.link_id = %lease.mailbox.link_id,
            mailbox.sync_generation = lease.mailbox.sync_generation,
            outlook.event = lease.event.kind(),
            outlook.attempts = lease.attempts,
            outlook.crm_jobs = tracing::field::Empty,
            outlook.refreshes = tracing::field::Empty,
            outlook.reindex_events = tracing::field::Empty,
            outlook.attachment_upload_ms = tracing::field::Empty,
            outlook.notifications = tracing::field::Empty,
            outlook.outcome = tracing::field::Empty,
            outlook.defer_reason = tracing::field::Empty,
            outlook.defer_seconds = tracing::field::Empty,
            outlook.effect = tracing::field::Empty,
            outlook.attachment_id = tracing::field::Empty,
            otel.status_description = tracing::field::Empty,
        );
        crate::trace_context::adopt(&span, lease.event.traceparent());
        let attribution = agent_attribution::context::Attribution {
            correlation_id: lease.event.agent_correlation_id(),
            routine_id: lease.event.routine_id(),
            ..Default::default()
        };
        if lease.unfinished_claims >= UNFINISHED_CLAIM_LIMIT {
            return self
                .abandon_unfinished(&lease)
                .instrument(span)
                .await
                .map(|_| ProjectionTick::Projected);
        }
        agent_attribution::context::scope_attribution(
            attribution,
            self.project_leased(&lease).instrument(span),
        )
        .await
        .map(|_| ProjectionTick::Projected)
    }

    /// Gives up on an event without projecting it, since projecting it is the
    /// likely cause of the workers that stopped. A later event for the link
    /// carries newer state and supersedes it.
    async fn abandon_unfinished(&self, lease: &ProjectionLease) -> Result<bool, MailboxError> {
        let span = Span::current();
        let error = MailboxError::ClaimsUnfinished(lease.unfinished_claims);
        self.repo
            .finish_projection(lease, Some(MessageRetry::Abandon))
            .await
            .inspect_err(|finish| record_failed(&span, lease.mailbox.link_id, finish))?;
        record_projection_abandoned(
            &span,
            lease.mailbox.link_id,
            lease.id,
            lease.event.kind(),
            lease.attempts,
            &error,
        );
        Err(error)
    }

    /// Projects a claimed event and records its outcome. A failure is retried
    /// and given up as a message read is (`message_retry`): the event's
    /// effects either succeed again on a retry or fail the same way, and a
    /// later event for the link carries newer state.
    async fn project_leased(&self, lease: &ProjectionLease) -> Result<bool, MailboxError> {
        let span = Span::current();
        let mut effects = EffectCounts::default();
        let result = super::maintain_lease(self.project(lease, &mut effects), || {
            self.repo.renew_projection(lease)
        })
        .await;
        span.record("outlook.crm_jobs", span_int(effects.crm_jobs));
        span.record("outlook.refreshes", i64::from(effects.refreshes));
        span.record("outlook.reindex_events", i64::from(effects.reindex_events));
        span.record("outlook.attachment_upload_ms", effects.attachment_upload_ms);
        span.record("outlook.notifications", i64::from(effects.notifications));
        let Err(error) = result else {
            self.repo
                .finish_projection(lease, None)
                .await
                .inspect_err(|finish| record_failed(&span, lease.mailbox.link_id, finish))?;
            record_done(&span, "imported");
            return Ok(true);
        };

        let retry = message_retry(&error, lease.attempts);
        self.repo
            .finish_projection(lease, Some(retry))
            .await
            .inspect_err(|finish| record_failed(&span, lease.mailbox.link_id, finish))?;
        match retry {
            _ if matches!(error, MailboxError::Stale) => {
                record_failed(&span, lease.mailbox.link_id, &error);
            }
            MessageRetry::After { seconds, .. } => {
                record_deferred(&span, lease.mailbox.link_id, &error, seconds);
            }
            MessageRetry::Abandon => record_projection_abandoned(
                &span,
                lease.mailbox.link_id,
                lease.id,
                lease.event.kind(),
                lease.attempts,
                &error,
            ),
        }
        Err(error)
    }

    async fn project(
        &self,
        lease: &ProjectionLease,
        effects: &mut EffectCounts,
    ) -> Result<(), MailboxError> {
        let Some(context) = self.repo.projection_context(lease).await? else {
            return Ok(());
        };
        match &lease.event {
            ProjectionEvent::LinkChanged => {}
            ProjectionEvent::LabelCatalogChanged { .. } => {
                if lease.from_current_generation {
                    self.effects
                        .label_catalog_changed(context.link.id, &context.viewers)
                        .await?;
                    effects.refreshes += 1;
                }
            }
            ProjectionEvent::ImportCompleted => {
                if lease.from_current_generation {
                    self.effects
                        .import_completed(context.link.id, &context.viewers)
                        .await?;
                    effects.refreshes += 1;
                }
            }
            ProjectionEvent::ReauthorizationRequired => {
                // A reconnect can obsolete a queued warning before delivery.
                if lease.from_current_generation && context.link.needs_reauth {
                    self.effects.reauthorization(lease.id, &context).await?;
                    self.effects
                        .publish(
                            EmailMacroEvent::link_reauth_required(LinkReauthRequiredMetadata {
                                link_id: context.link.id,
                                owner: context.link.macro_id.clone(),
                                email_address: context.link.email_address.0.as_ref().into(),
                                observed_at: context
                                    .link
                                    .last_sync_error_at
                                    .unwrap_or_else(chrono::Utc::now),
                            })
                            .with_event_id(lease.id),
                        )
                        .await?;
                }
            }
            ProjectionEvent::ContactsChanged {
                thread_ids,
                self_photo,
            } => {
                if !thread_ids.is_empty() {
                    self.effects
                        .publish(
                            EmailMacroEvent::threads_reindex_requested(
                                ThreadsReindexRequestedMetadata {
                                    link_id: context.link.id,
                                    owner: context.link.macro_id.clone(),
                                    thread_ids: thread_ids.clone(),
                                    reason: ThreadsReindexReason::ContactsChanged,
                                },
                            )
                            .with_event_id(lease.id),
                        )
                        .await?;
                    effects.reindex_events += 1;
                }
                if *self_photo {
                    self.effects
                        .photo_refresh(context.link.id, &context.viewers)
                        .await?;
                    effects.refreshes += 1;
                }
            }
            ProjectionEvent::AddressBookContacts { emails } => {
                self.effects
                    .contacts(address_book(&context, emails))
                    .await?;
            }
            ProjectionEvent::LinkConnected { is_new, .. } => {
                if *is_new {
                    self.effects
                        .publish(
                            EmailMacroEvent::link_connected(LinkConnectedMetadata {
                                link_id: context.link.id,
                                owner: context.link.macro_id.clone(),
                                email_address: context.link.email_address.0.as_ref().to_owned(),
                                provider: context.link.provider.as_str().into(),
                                is_primary: context.link.is_primary,
                                connected_at: context.link.created_at,
                            })
                            .with_event_id(lease.id),
                        )
                        .await?;
                }
            }
            ProjectionEvent::AttachmentRecheck { .. } => {
                if lease.from_current_generation
                    && context
                        .message
                        .as_ref()
                        .is_some_and(|message| message.is_present)
                {
                    let started = Instant::now();
                    self.effects
                        .attachments(lease.mailbox, &context, true)
                        .await?;
                    effects.attachment_upload_ms += elapsed_ms(started);
                }
                return Ok(());
            }
            ProjectionEvent::Absent { thread_id, .. } => {
                self.reindex(&context.link, *thread_id, effects).await?;
            }
            ProjectionEvent::Organization {
                thread_id,
                actor,
                action,
                labels_gained,
                ..
            } => {
                // A category Macro wrote reports what the thread gained on its
                // own event; one first seen confirming that write, on a label
                // event of the provider's.
                if let (Some(actor), Some(action)) = (actor, action) {
                    let event =
                        organization_event(&context.link, *thread_id, actor.clone(), action)
                            .with_event_id(lease.id);
                    let event = match labels_gained {
                        Some(gained) => event.with_labels_gained(
                            gained.message_id,
                            gained.label_ids.clone(),
                            gained.automated,
                        ),
                        None => event,
                    };
                    self.effects.publish(event).await?;
                } else if let Some(gained) = labels_gained {
                    self.publish_gained(&context.link, *thread_id, gained)
                        .await?;
                }
                self.reindex(&context.link, *thread_id, effects).await?;
            }
            ProjectionEvent::Message {
                actor,
                message_id,
                thread_id,
                is_import,
                is_new,
                is_new_thread,
                was_draft,
                version,
                calendar_parts,
                labels_gained,
                ..
            } => {
                let Some(current) = &context.message else {
                    return Ok(());
                };
                let message = &current.message;
                let import = *is_import || !lease.from_current_generation;
                // Persisted mail is already readable. List freshness must not
                // wait for notification policy, CRM or attachment side effects.
                match self
                    .effects
                    .refresh(context.link.id, &context.viewers)
                    .await
                {
                    Ok(()) => effects.refreshes += 1,
                    Err(error) => {
                        tracing::warn!(link_id = %context.link.id, %error, "Mailbox list refresh deferred to the next client read")
                    }
                }
                if current.is_present {
                    if !message.is_draft {
                        if version == &current.version {
                            self.effects
                                .invitations(*message_id, &invitation_snapshots(calendar_parts))
                                .await?;
                        }
                        let correspondence = correspondence(&context);
                        let crm_jobs = correspondence.contacts.len();
                        self.effects.contacts(correspondence).await?;
                        effects.crm_jobs += crm_jobs;
                    }
                    // Received mail reports what it gave its thread on its own
                    // event; sent mail and a stored message, on a label event of
                    // the provider's; mail arriving in spam or trash, nowhere.
                    let gained = labels_gained.as_ref().filter(|_| !import);
                    let event =
                        live_event(&context, *is_new, *is_new_thread, *was_draft, actor.clone())
                            .filter(|_| !import);
                    let (carried, apart) =
                        match (event.as_ref().map(EmailMacroEvent::arrival_gains), gained) {
                            (Some(ArrivalGains::OnThisEvent), Some(gained)) => {
                                (gained.label_ids.clone(), None)
                            }
                            (Some(ArrivalGains::OnLabelEvent) | None, gained) => {
                                (Vec::new(), gained)
                            }
                            _ => (Vec::new(), None),
                        };
                    if let Some(event) = event {
                        let event = event.with_arrival_labels(carried);
                        self.effects.publish(event.with_event_id(lease.id)).await?;
                    }
                    if let Some(gained) = apart {
                        self.publish_gained(&context.link, *thread_id, gained)
                            .await?;
                    }
                    if should_notify(import, *is_new, current)
                        && let Some(notification) = notification(&context)
                    {
                        self.effects.notify(notification).await?;
                        effects.notifications += 1;
                    }
                }
                self.reindex(&context.link, *thread_id, effects).await?;
                if current.is_present {
                    let started = Instant::now();
                    self.effects
                        .attachments(lease.mailbox, &context, import)
                        .await?;
                    effects.attachment_upload_ms += elapsed_ms(started);
                }
                return Ok(());
            }
        }
        self.effects
            .refresh(context.link.id, &context.viewers)
            .await?;
        effects.refreshes += 1;
        Ok(())
    }

    /// Publish the categories a thread gained from the provider.
    async fn publish_gained(
        &self,
        link: &Link,
        thread_id: Uuid,
        gained: &LabelsGained,
    ) -> Result<(), MailboxError> {
        tracing::info!(
            link_id = %link.id,
            %thread_id,
            labels = span_int(gained.label_ids.len()),
            "thread gained categories in Outlook"
        );
        self.effects
            .publish(
                EmailMacroEvent::thread_labels_updated(ThreadLabelsUpdatedMetadata {
                    link_id: link.id,
                    owner: link.macro_id.clone(),
                    actor: None,
                    thread_id,
                    added: Vec::new(),
                    removed: Vec::new(),
                    origin: EmailEventOrigin::ProviderSync,
                    message_id: gained.message_id,
                    labels_gained: gained.label_ids.clone(),
                    automated: gained.automated,
                })
                .with_event_id(gained.event_id),
            )
            .await
    }

    async fn reindex(
        &self,
        link: &Link,
        thread: Uuid,
        effects: &mut EffectCounts,
    ) -> Result<(), MailboxError> {
        self.effects
            .publish(EmailMacroEvent::thread_reindex_requested(
                link.id,
                link.macro_id.clone(),
                thread,
            ))
            .await?;
        effects.reindex_events += 1;
        Ok(())
    }
}

/// Downstream effects one projection produced, for its span.
#[derive(Default)]
struct EffectCounts {
    crm_jobs: usize,
    refreshes: u32,
    reindex_events: u32,
    attachment_upload_ms: i64,
    notifications: u32,
}

impl ProjectionEvent {
    /// The event's kind, as its payload's `kind` tag names it.
    fn kind(&self) -> &'static str {
        match self {
            Self::LinkChanged => "link_changed",
            Self::LabelCatalogChanged { .. } => "label_catalog_changed",
            Self::ImportCompleted => "import_completed",
            Self::AttachmentRecheck { .. } => "attachment_recheck",
            Self::ReauthorizationRequired => "reauthorization_required",
            Self::ContactsChanged { .. } => "contacts_changed",
            Self::AddressBookContacts { .. } => "address_book_contacts",
            Self::Message { .. } => "message",
            Self::Absent { .. } => "absent",
            Self::Organization { .. } => "organization",
            Self::LinkConnected { .. } => "link_connected",
        }
    }
}

fn invitation_snapshots(parts: &[CalendarPart]) -> Vec<CalendarInvitation> {
    #[cfg(feature = "calendar_invitations")]
    {
        let content = parts
            .iter()
            .filter_map(|part| part.inline_data.as_deref())
            .collect::<Vec<_>>();
        crate::calendar_invitation_parser::parse_invitation_parts(&content)
    }
    #[cfg(not(feature = "calendar_invitations"))]
    {
        let _ = parts;
        Vec::new()
    }
}

fn live_event(
    context: &ProjectionContext,
    is_new: bool,
    is_new_thread: bool,
    was_draft: bool,
    actor: Option<MacroUserIdStr<'static>>,
) -> Option<EmailMacroEvent> {
    let current = context.message.as_ref()?;
    let message = &current.message;
    let provider_message_id = message.provider_id.clone()?;
    let provider_thread_id = message.provider_thread_id.clone()?;
    let link = &context.link;
    if message.is_draft {
        return Some(EmailMacroEvent::message_draft_synced(
            MessageDraftSyncedMetadata {
                link_id: link.id,
                owner: link.macro_id.clone(),
                message_id: message.db_id,
                provider_message_id,
                thread_id: message.thread_db_id,
                provider_thread_id,
                is_spam_or_trash: current.in_trash || current.in_junk,
            },
        ));
    }
    if !(is_new || was_draft && message.is_sent) {
        return None;
    }
    if message.is_sent {
        let origin = if actor.is_some() {
            EmailEventOrigin::UserAction
        } else {
            EmailEventOrigin::ProviderSync
        };
        Some(EmailMacroEvent::message_sent(MessageSentMetadata {
            link_id: link.id,
            owner: link.macro_id.clone(),
            actor,
            message_id: message.db_id,
            provider_message_id,
            thread_id: message.thread_db_id,
            provider_thread_id,
            subject: message.subject.clone(),
            to_emails: message.to.iter().map(|c| c.email.clone()).collect(),
            cc_emails: message.cc.iter().map(|c| c.email.clone()).collect(),
            origin,
            sent_at: message
                .sent_at
                .or(message.internal_date_ts)
                .unwrap_or(message.created_at),
        }))
    } else {
        Some(EmailMacroEvent::message_received(MessageReceivedMetadata {
            link_id: link.id,
            owner: link.macro_id.clone(),
            message_id: message.db_id,
            provider_message_id,
            thread_id: message.thread_db_id,
            provider_thread_id,
            is_new_thread,
            subject: message.subject.clone(),
            from_email: message.from.as_ref().map(|c| c.email.clone()),
            from_name: message.from.as_ref().and_then(|c| c.name.clone()),
            to_emails: message.to.iter().map(|c| c.email.clone()).collect(),
            attachment_count: message.attachments.len() as u32,
            is_spam_or_trash: current.in_trash || current.in_junk,
            received_at: message.internal_date_ts,
            labels_gained: Vec::new(),
        }))
    }
}

/// Only live mail new to Macro and new by `notifies_as_new_mail` (unread, and
/// not dated long before it was stored) notifies.
fn should_notify(import: bool, is_new: bool, current: &ProjectedMessage) -> bool {
    let message = &current.message;
    !import
        && is_new
        && current.is_present
        && current.in_inbox
        && current.thread_inbox_visible
        && !current.in_trash
        && !current.in_junk
        && !message.is_draft
        && !message.is_sent
        && notifies_as_new_mail(
            message.is_read,
            message.internal_date_ts,
            message.created_at,
        )
        && !message
            .from
            .as_ref()
            .is_some_and(|c| email_utils::is_macro_notification_sender(&c.email))
}

fn correspondence(context: &ProjectionContext) -> CorrespondenceProjection {
    let mut result = CorrespondenceProjection {
        link_id: context.link.id,
        owner: context.link.macro_id.clone(),
        provider: context.link.provider,
        is_sent: false,
        contacts: Vec::new(),
        connections: Vec::new(),
    };
    let Some(current) = &context.message else {
        return result;
    };
    let message = &current.message;
    result.is_sent = message.is_sent;
    if message.is_draft || is_waiting_to_be_sent(current) {
        return result;
    }
    let addresses: Vec<_> = if message.is_sent {
        message
            .to
            .iter()
            .chain(&message.cc)
            .chain(&message.bcc)
            .collect()
    } else {
        message.from.iter().collect()
    };
    // Mail in junk or trash when it is projected connects nobody, and
    // connections are never removed. The owner's own addresses are contacts
    // like anyone else's, but are not sent to CRM.
    let connects = !current.in_junk && !current.in_trash;
    let own_address = context.link.email_address.0.as_ref();
    let mut seen = HashSet::new();
    for contact in addresses {
        let address = contact.email.trim().to_ascii_lowercase();
        if !seen.insert(address.clone()) {
            continue;
        }
        let Ok(person) = MacroUserIdStr::try_from_email(&address) else {
            continue;
        };
        if connects && !email_utils::is_generic_email(&address) {
            result.connections.push(person);
        }
        if address.eq_ignore_ascii_case(own_address) {
            continue;
        }
        result.contacts.push(CorrespondenceContact {
            email: address,
            name: contact.name.clone(),
            at: message.internal_date_ts.unwrap_or(message.created_at),
        });
    }
    result
}

/// A send Macro has queued that the provider hasn't made yet: Macro's row is
/// no longer a draft, but the provider still holds the message as one. It is
/// no more correspondence than a draft, whichever of the owner's addresses it
/// is from.
fn is_waiting_to_be_sent(current: &ProjectedMessage) -> bool {
    !current.message.is_sent && current.provider_is_draft
}

/// The owner's address-book entries as contacts: each distinct, non-generic
/// address, as written and lowercased, the owner's own included. Saved
/// addresses are not correspondence, so nothing is sent to CRM.
fn address_book(context: &ProjectionContext, emails: &[String]) -> CorrespondenceProjection {
    let mut seen = HashSet::new();
    let connections = emails
        .iter()
        .map(|email| email.trim().to_ascii_lowercase())
        .filter(|email| !email_utils::is_generic_email(email) && seen.insert(email.clone()))
        .filter_map(|email| MacroUserIdStr::try_from_email(&email).ok())
        .collect();
    CorrespondenceProjection {
        link_id: context.link.id,
        owner: context.link.macro_id.clone(),
        provider: context.link.provider,
        is_sent: false,
        contacts: Vec::new(),
        connections,
    }
}

fn notification(context: &ProjectionContext) -> Option<MailboxNotification> {
    let current = context.message.as_ref()?;
    // Signal mail notifies every viewer, with a push; a staff inbox also
    // raises the in-app row for the rest of its inbox mail.
    if !current.is_signal && !context.link.macro_id.is_macro_staff() {
        return None;
    }
    if context.viewers.is_empty() {
        return None;
    }
    let message = &current.message;
    Some(MailboxNotification {
        id: message.db_id,
        recipients: context.viewers.clone(),
        sender: message
            .from
            .as_ref()
            .map(|c| c.name.clone().unwrap_or_else(|| c.email.clone())),
        sender_id: message
            .from
            .as_ref()
            .and_then(|c| MacroUserIdStr::try_from_email(&c.email).ok()),
        to_email: context.link.email_address.0.as_ref().to_owned(),
        subject: message.subject.clone().unwrap_or_default(),
        snippet: message.snippet.clone().unwrap_or_default(),
        thread_id: message.thread_db_id,
        signal: current.is_signal,
        push: current.is_signal,
    })
}

fn organization_event(
    link: &Link,
    thread_id: Uuid,
    actor: MacroUserIdStr<'static>,
    action: &crate::models::mailbox_action::MailboxAction,
) -> EmailMacroEvent {
    use crate::models::mailbox_action::MailboxAction;
    let link_id = link.id;
    let owner = link.macro_id.clone();
    let actor = Some(actor);
    let origin = EmailEventOrigin::UserAction;
    match action {
        MailboxAction::Read(value) => EmailMacroEvent::thread_read(ThreadReadMetadata {
            link_id,
            owner,
            actor,
            thread_id,
            is_read: *value,
            origin,
        }),
        MailboxAction::Flagged(value) => EmailMacroEvent::thread_starred(ThreadStarredMetadata {
            link_id,
            owner,
            actor,
            thread_id,
            starred: *value,
            origin,
        }),
        MailboxAction::Archived(value) => {
            EmailMacroEvent::thread_archived(ThreadArchivedMetadata {
                link_id,
                owner,
                actor,
                thread_id,
                archived: *value,
                origin,
            })
        }
        MailboxAction::Trashed(value) => EmailMacroEvent::thread_trashed(ThreadTrashedMetadata {
            link_id,
            owner,
            actor,
            thread_id,
            trashed: *value,
            origin,
        }),
        MailboxAction::Junk(value) => {
            EmailMacroEvent::thread_spam_changed(ThreadSpamChangedMetadata {
                link_id,
                owner,
                actor,
                thread_id,
                spam: *value,
                origin,
            })
        }
        MailboxAction::Category { name, present } => {
            let labels = vec![LabelRef {
                label_id: None,
                provider_label_id: name.clone(),
                name: Some(name.clone()),
            }];
            let (added, removed) = if *present {
                (labels, vec![])
            } else {
                (vec![], labels)
            };
            EmailMacroEvent::thread_labels_updated(ThreadLabelsUpdatedMetadata {
                link_id,
                owner,
                actor,
                thread_id,
                added,
                removed,
                origin,
                message_id: None,
                labels_gained: Vec::new(),
                automated: false,
            })
        }
    }
}
