use super::*;
use crate::mailbox::{DatabaseFailure, EffectFailure};
use crate::models::error::LOCK_NOT_AVAILABLE;
use email_types::service::{address::ContactInfo, link::UserProvider};

fn context() -> ProjectionContext {
    let link_id = Uuid::now_v7();
    let owner = MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap();
    let now = chrono::Utc::now();
    let message = serde_json::from_value(serde_json::json!({
        "db_id":Uuid::now_v7(),"thread_db_id":Uuid::now_v7(),"link_id":link_id,"provider_id":"message","provider_thread_id":"conversation",
        "subject":"Subject","snippet":"Snippet","internal_date_ts":now,"is_read":false,"is_starred":false,"is_draft":false,"is_sent":false,
        "has_attachments":false,"to":[],"cc":[],"bcc":[],"labels":[],"attachments":[],"attachments_draft":[],"attachments_forwarded":[],"created_at":now,"updated_at":now,
        "from":{"email":"sender@example.com","name":"Sender"}
    })).unwrap();
    ProjectionContext {
        link: Link {
            id: link_id,
            macro_id: owner.clone(),
            fusionauth_user_id: "owner".into(),
            email_address: macro_user_id::email::EmailStr::try_from("owner@example.com".to_owned())
                .unwrap(),
            provider: UserProvider::Outlook,
            is_sync_active: true,
            is_primary: true,
            needs_reauth: false,
            last_sync_error_at: None,
            created_at: now,
            updated_at: now,
        },
        message: Some(ProjectedMessage {
            message,
            in_inbox: true,
            in_trash: false,
            in_junk: false,
            is_present: true,
            thread_inbox_visible: true,
            is_signal: true,
            version: Some("v1".into()),
            provider_is_draft: false,
        }),
        viewers: HashSet::from([
            owner,
            MacroUserIdStr::try_from("macro|staff@macro.com".to_owned()).unwrap(),
        ]),
    }
}

#[test]
fn historical_imports_and_removed_messages_never_notify() {
    let mut context = context();
    let current = context.message.as_mut().unwrap();
    assert!(should_notify(false, true, current));
    assert!(!should_notify(true, true, current));
    assert!(!should_notify(false, false, current));
    current.is_present = false;
    assert!(!should_notify(false, true, current));
}

#[test]
fn sent_drafts_trash_and_macro_notifications_do_not_notify() {
    let mut context = context();
    let current = context.message.as_mut().unwrap();
    current.message.is_sent = true;
    assert!(!should_notify(false, true, current));
    current.message.is_sent = false;
    current.message.is_draft = true;
    assert!(!should_notify(false, true, current));
    current.message.is_draft = false;
    current.in_trash = true;
    assert!(!should_notify(false, true, current));
    current.in_trash = false;
    current.message.from = Some(ContactInfo {
        email: "notifications@notification.macro.com".into(),
        ..Default::default()
    });
    assert!(!should_notify(false, true, current));
}

#[test]
fn mail_already_read_when_it_arrives_does_not_notify() {
    let mut context = context();
    let current = context.message.as_mut().unwrap();
    assert!(should_notify(false, true, current));
    current.message.is_read = true;
    assert!(!should_notify(false, true, current));
}

#[test]
fn mail_dated_more_than_seven_days_before_it_was_stored_does_not_notify() {
    let mut context = context();
    let current = context.message.as_mut().unwrap();
    let stored_at = current.message.created_at;
    current.message.internal_date_ts = Some(stored_at - chrono::Duration::days(6));
    assert!(should_notify(false, true, current));
    current.message.internal_date_ts = Some(stored_at - chrono::Duration::days(200));
    assert!(!should_notify(false, true, current));
}

#[test]
fn signal_mail_pushes_to_every_viewer_under_a_stable_id() {
    let context = context();
    let first = notification(&context).unwrap();
    let retry = notification(&context).unwrap();
    assert_eq!(first.id, retry.id);
    assert_eq!(first.recipients, context.viewers);
    assert!(first.push);
    assert!(first.signal);
}

#[test]
fn other_inbox_mail_notifies_only_a_staff_inbox_without_push() {
    let mut context = context();
    context.message.as_mut().unwrap().is_signal = false;
    assert!(notification(&context).is_none());

    context.link.macro_id = context
        .viewers
        .iter()
        .find(|viewer| viewer.is_macro_staff())
        .cloned()
        .unwrap();
    let staff = notification(&context).unwrap();
    assert_eq!(staff.recipients, context.viewers);
    assert!(!staff.push);
    assert!(!staff.signal);
}

#[test]
fn user_category_keeps_its_event_type_and_publication_identity() {
    use macro_event_broker_core::MacroEvent;
    let context = context();
    let id = Uuid::now_v7();
    let action = crate::models::mailbox_action::MailboxAction::Category {
        name: "TRASH".into(),
        present: true,
    };
    let first = organization_event(
        &context.link,
        Uuid::now_v7(),
        context.link.macro_id.clone(),
        &action,
    )
    .with_event_id(id);
    assert_eq!(first.event().event_id, id);
    assert!(matches!(
        first.event().event,
        EmailTopicEvent::ThreadLabelsUpdated(_)
    ));
}

#[tokio::test]
async fn persisted_projection_restores_invocation_when_publishing_later() {
    use macro_event_broker_core::MacroEvent;
    let context = context();
    let id = Uuid::now_v7();
    let event: ProjectionEvent = serde_json::from_value(serde_json::json!({
        "kind": "organization", "thread_id": Uuid::now_v7(),
        "agent_correlation_id": id,
    }))
    .unwrap();
    let persisted = serde_json::to_vec(&event).unwrap();
    let restored: ProjectionEvent = serde_json::from_slice(&persisted).unwrap();
    let published = agent_attribution::context::scope(restored.agent_correlation_id(), async {
        organization_event(
            &context.link,
            Uuid::now_v7(),
            context.link.macro_id.clone(),
            &crate::models::mailbox_action::MailboxAction::Category {
                name: "TRASH".into(),
                present: true,
            },
        )
    })
    .await;
    assert_eq!(published.event().agent_correlation_id, Some(id));
    let legacy: ProjectionEvent = serde_json::from_value(
        serde_json::json!({"kind": "organization", "thread_id": Uuid::now_v7()}),
    )
    .unwrap();
    assert_eq!(legacy.agent_correlation_id(), None);
}

#[test]
fn refused_attachments_stop_sooner_and_worker_failures_never_count() {
    let gone = MailboxError::Provider(EmailApiError::NotFound);
    assert_eq!(attachment_failure_limit(&gone), Some(3));

    let upload = MailboxError::Effect(EffectFailure::AttachmentUpload {
        attachment_id: Uuid::nil(),
    });
    assert_eq!(attachment_failure_limit(&upload), Some(50));

    let lock_timeout = MailboxError::database(DatabaseFailure::Sqlstate(LOCK_NOT_AVAILABLE.into()));
    for error in [lock_timeout, MailboxError::Stale] {
        assert_eq!(attachment_failure_limit(&error), None);
    }
}

/// Serves one event and records what projecting it publishes.
struct OneEvent {
    event: std::sync::Mutex<Option<ProjectionEvent>>,
    context: std::sync::Mutex<Option<ProjectionContext>>,
    current_generation: bool,
}

impl MailboxProjectionRepository for OneEvent {
    async fn renew_projection(&self, _: &ProjectionLease) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn claim_projection(&self, lease_id: Uuid) -> Result<ProjectionClaim, MailboxError> {
        Ok(self
            .event
            .lock()
            .unwrap()
            .take()
            .map_or(ProjectionClaim::Idle, |event| {
                ProjectionClaim::Acquired(Box::new(ProjectionLease {
                    id: Uuid::now_v7(),
                    lease_id,
                    mailbox: MailboxKey {
                        link_id: Uuid::nil(),
                        sync_generation: 1,
                        grant_generation: 1,
                    },
                    event,
                    from_current_generation: self.current_generation,
                    attempts: 1,
                    unfinished_claims: 0,
                }))
            }))
    }
    async fn projection_context(
        &self,
        _: &ProjectionLease,
    ) -> Result<Option<ProjectionContext>, MailboxError> {
        Ok(self.context.lock().unwrap().take())
    }
    async fn finish_projection(
        &self,
        _: &ProjectionLease,
        retry: Option<MessageRetry>,
    ) -> Result<(), MailboxError> {
        assert!(retry.is_none());
        Ok(())
    }
}

#[derive(Default, Clone)]
struct Published(
    std::sync::Arc<std::sync::Mutex<Vec<macro_event_broker_core::Event<EmailTopicEvent>>>>,
    /// The connections each `contacts` effect carried.
    std::sync::Arc<std::sync::Mutex<Vec<Vec<MacroUserIdStr<'static>>>>>,
    /// The viewers each `label_catalog_changed` effect told.
    std::sync::Arc<std::sync::Mutex<Vec<HashSet<MacroUserIdStr<'static>>>>>,
);

impl MailboxProjectionEffects for Published {
    async fn publish(&self, event: EmailMacroEvent) -> Result<(), MailboxError> {
        use macro_event_broker_core::MacroEvent;
        self.0.lock().unwrap().push(event.event().clone());
        Ok(())
    }
    async fn refresh(
        &self,
        _: Uuid,
        _: &HashSet<MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn import_completed(
        &self,
        _: Uuid,
        _: &HashSet<MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn label_catalog_changed(
        &self,
        _: Uuid,
        viewers: &HashSet<MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        self.2.lock().unwrap().push(viewers.clone());
        Ok(())
    }
    async fn notify(&self, _: MailboxNotification) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn contacts(&self, correspondence: CorrespondenceProjection) -> Result<(), MailboxError> {
        self.1.lock().unwrap().push(correspondence.connections);
        Ok(())
    }
    async fn attachments(
        &self,
        _: MailboxKey,
        _: &ProjectionContext,
        _: bool,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn invitations(&self, _: Uuid, _: &[CalendarInvitation]) -> Result<(), MailboxError> {
        Ok(())
    }
}

fn people(emails: &[&str]) -> Vec<MacroUserIdStr<'static>> {
    emails
        .iter()
        .map(|email| MacroUserIdStr::try_from_email(email).unwrap())
        .collect()
}

#[test]
fn correspondence_connects_own_and_tagged_addresses_and_junk_or_trash_connects_nobody() {
    for (junk, trash) in [(false, false), (true, false), (false, true)] {
        let mut context = context();
        let current = context.message.as_mut().unwrap();
        current.in_junk = junk;
        current.in_trash = trash;
        current.message.is_sent = true;
        current.message.to = [
            " Owner@Example.com ",
            "pal+news@example.com",
            "pal@example.com",
        ]
        .into_iter()
        .map(|email| ContactInfo {
            email: email.into(),
            ..Default::default()
        })
        .collect();

        let result = correspondence(&context);

        let expected = if junk || trash {
            vec![]
        } else {
            people(&[
                "owner@example.com",
                "pal+news@example.com",
                "pal@example.com",
            ])
        };
        assert_eq!(result.connections, expected);
        // The owner is never sent to CRM.
        let crm: Vec<_> = result.contacts.iter().map(|c| c.email.as_str()).collect();
        assert_eq!(crm, ["pal+news@example.com", "pal@example.com"]);
    }
}

/// `context()` holding a mail from `from` to a colleague: neither a draft nor
/// sent by Macro's row, and `provider_is_draft` by the provider's state.
fn unsent_mail(from: &str, provider_is_draft: bool) -> ProjectionContext {
    let mut context = context();
    let current = context.message.as_mut().unwrap();
    current.provider_is_draft = provider_is_draft;
    current.in_inbox = !provider_is_draft;
    let message = &mut current.message;
    message.is_draft = false;
    message.is_sent = false;
    message.from = Some(ContactInfo {
        email: from.into(),
        ..Default::default()
    });
    message.to = vec![ContactInfo {
        email: "pal@example.com".into(),
        ..Default::default()
    }];
    context
}

#[test]
fn queued_mail_from_the_owners_address_connects_nobody() {
    let result = correspondence(&unsent_mail("Owner@example.com", true));

    assert_eq!(result.connections, []);
    assert!(result.contacts.is_empty());
}

#[test]
fn queued_mail_from_an_alias_of_the_owner_connects_nobody() {
    // Not the link's address: any address the owner sends from.
    let result = correspondence(&unsent_mail("owner.alias@example.com", true));

    assert_eq!(result.connections, []);
    assert!(result.contacts.is_empty());
}

#[test]
fn a_received_note_to_self_connects_the_owner_as_before() {
    let result = correspondence(&unsent_mail("Owner@example.com", false));

    assert_eq!(result.connections, people(&["owner@example.com"]));
    // The owner is never sent to CRM.
    assert!(result.contacts.is_empty());
}

#[tokio::test]
async fn address_book_contacts_connect_each_saved_address_as_written() {
    let published = Published::default();
    let repository = OneEvent {
        event: std::sync::Mutex::new(Some(
            serde_json::from_value(serde_json::json!({
                "kind": "address_book_contacts",
                "emails": [" Owner@Example.com", "pal+news@example.com", "noreply@example.com", "PAL+news@example.com"],
            }))
            .unwrap(),
        )),
        context: std::sync::Mutex::new(Some(context())),
        current_generation: true,
    };

    MailboxProjectionService::new(repository, published.clone())
        .project_once()
        .await
        .unwrap();

    assert_eq!(
        *published.1.lock().unwrap(),
        [people(&["owner@example.com", "pal+news@example.com"])]
    );
}

/// The viewers told the label catalog changed, for one projected event.
async fn catalog_announcements(current_generation: bool) -> Vec<HashSet<MacroUserIdStr<'static>>> {
    let published = Published::default();
    let repository = OneEvent {
        event: std::sync::Mutex::new(Some(
            serde_json::from_value(serde_json::json!({ "kind": "label_catalog_changed" })).unwrap(),
        )),
        context: std::sync::Mutex::new(Some(context())),
        current_generation,
    };
    MailboxProjectionService::new(repository, published.clone())
        .project_once()
        .await
        .unwrap();
    published.2.lock().unwrap().clone()
}

// When this fails, a category added or removed in Outlook shows in an open
// Mail tab only after a reload.
#[tokio::test]
async fn a_changed_label_catalog_reaches_every_viewer_of_the_inbox() {
    assert_eq!(catalog_announcements(true).await, [context().viewers]);
}

#[tokio::test]
async fn a_catalog_change_from_an_older_sync_generation_reaches_nobody() {
    assert!(catalog_announcements(false).await.is_empty());
}

/// The events that report labels a thread gained, and those labels.
async fn gains(
    event: serde_json::Value,
    context: ProjectionContext,
    current_generation: bool,
) -> Vec<(macro_event_broker_core::Event<EmailTopicEvent>, Vec<Uuid>)> {
    let published = Published::default();
    let repository = OneEvent {
        event: std::sync::Mutex::new(Some(serde_json::from_value(event).unwrap())),
        context: std::sync::Mutex::new(Some(context)),
        current_generation,
    };
    MailboxProjectionService::new(repository, published.clone())
        .project_once()
        .await
        .unwrap();
    let events = published.0.lock().unwrap().clone();
    events
        .into_iter()
        .filter_map(|event| {
            let gained = match &event.event {
                EmailTopicEvent::MessageReceived(metadata) => metadata.labels_gained.clone(),
                EmailTopicEvent::ThreadLabelsUpdated(metadata) => metadata.labels_gained.clone(),
                _ => Vec::new(),
            };
            (!gained.is_empty()).then_some((event, gained))
        })
        .collect()
}

fn gained(event_id: Uuid, automated: bool) -> serde_json::Value {
    serde_json::json!({
        "event_id": event_id, "label_ids": [Uuid::from_u128(9)],
        "message_id": null, "automated": automated,
    })
}

fn message_event(
    is_import: bool,
    is_new: bool,
    labels_gained: serde_json::Value,
) -> serde_json::Value {
    serde_json::json!({
        "kind": "message", "message_id": Uuid::now_v7(), "thread_id": Uuid::now_v7(),
        "provider_id": "message", "is_import": is_import, "is_new": is_new, "was_draft": false,
        "is_draft": false, "is_sent": false, "calendar_parts": [], "labels_gained": labels_gained,
    })
}

#[tokio::test]
async fn arriving_mail_reports_its_categories_on_its_received_event() {
    let reported = gains(
        message_event(false, true, gained(Uuid::now_v7(), false)),
        context(),
        true,
    )
    .await;
    assert_eq!(reported.len(), 1);
    assert!(matches!(
        reported[0].0.event,
        EmailTopicEvent::MessageReceived(_)
    ));
    assert_eq!(reported[0].1, [Uuid::from_u128(9)]);
}

#[tokio::test]
async fn sent_mail_reports_its_categories_on_a_label_event_and_spam_reports_none() {
    let mut sent = context();
    sent.message.as_mut().unwrap().message.is_sent = true;
    let id = Uuid::now_v7();
    let reported = gains(message_event(false, true, gained(id, false)), sent, true).await;
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].0.event_id, id);
    assert!(matches!(
        reported[0].0.event,
        EmailTopicEvent::ThreadLabelsUpdated(_)
    ));

    let mut junk = context();
    junk.message.as_mut().unwrap().in_junk = true;
    let reported = gains(
        message_event(false, true, gained(Uuid::now_v7(), false)),
        junk,
        true,
    )
    .await;
    assert!(reported.is_empty());
}

#[tokio::test]
async fn a_stored_message_reports_its_new_categories_under_their_own_id() {
    let id = Uuid::now_v7();
    let reported = gains(
        message_event(false, false, gained(id, false)),
        context(),
        true,
    )
    .await;
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].0.event_id, id);
    let EmailTopicEvent::ThreadLabelsUpdated(metadata) = &reported[0].0.event else {
        unreachable!()
    };
    assert_eq!(metadata.origin, EmailEventOrigin::ProviderSync);
    assert!(!metadata.automated);
}

#[tokio::test]
async fn imports_and_older_generations_report_no_categories() {
    for (case, event, current) in [
        (
            "import",
            message_event(true, true, gained(Uuid::now_v7(), false)),
            true,
        ),
        (
            "older generation",
            message_event(false, false, gained(Uuid::now_v7(), false)),
            false,
        ),
        (
            "nothing gained",
            message_event(false, false, serde_json::Value::Null),
            true,
        ),
    ] {
        assert!(gains(event, context(), current).await.is_empty(), "{case}");
    }
}

#[tokio::test]
async fn a_category_written_in_macro_keeps_who_wrote_it() {
    let routine = Uuid::now_v7();
    let event = serde_json::json!({
        "kind": "organization", "thread_id": Uuid::now_v7(), "actor": "macro|owner@example.com",
        "action": {"kind": "category", "value": {"name": "Finance", "present": true}},
        "routine_id": routine, "labels_gained": gained(Uuid::now_v7(), true),
    });
    let reported = gains(event, context(), true).await;
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].0.routine_id, Some(routine));
    let EmailTopicEvent::ThreadLabelsUpdated(metadata) = &reported[0].0.event else {
        unreachable!()
    };
    assert!(metadata.automated);
    assert_eq!(metadata.origin, EmailEventOrigin::UserAction);
}
