use super::super::test_support::*;
use super::*;
use serde_json::json;

#[tokio::test]
async fn pages_all_candidates_and_redelivery_deduplicates_using_owner_not_actor() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = (0..5).map(|_| configuration()).collect();
    let access = Arc::new(Access::default());
    let service = EventAdmissionService::new(
        repo.clone(),
        access.clone(),
        Arc::new(Delegates::default()),
        2.try_into().unwrap(),
    );
    let event = incoming();
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 5 }
    );
    assert_eq!(repo.0.lock().unwrap().pages.len(), 4);
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    assert_eq!(repo.0.lock().unwrap().pending.len(), 5);
    assert!(
        access
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|owner| owner == &user())
    );
}

#[tokio::test]
async fn partial_fanout_failure_is_not_acknowledged_and_replay_is_safe() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![configuration(), configuration()];
    repo.0.lock().unwrap().fail_page = Some(2);
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        Arc::new(Delegates::default()),
        1.try_into().unwrap(),
    );
    let event = incoming();
    assert!(service.ingest(&event).await.is_err());
    assert_eq!(repo.0.lock().unwrap().pending.len(), 1);
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert_eq!(repo.0.lock().unwrap().pending.len(), 2);
}

/// Every span field and event field recorded while it is the default subscriber.
#[derive(Clone, Default)]
struct RecordedFields(Arc<std::sync::Mutex<Vec<String>>>);

impl tracing::field::Visit for RecordedFields {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{}={value}", field.name()));
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{}={value:?}", field.name()));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RecordedFields {
    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        values.record(&mut self.clone());
    }
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        event.record(&mut self.clone());
    }
}

#[tokio::test]
async fn a_failed_admission_marks_its_span_without_the_report() {
    use tracing_subscriber::layer::SubscriberExt;
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![configuration()];
    repo.0.lock().unwrap().fail_page = Some(1);
    let service = EventAdmissionService::new(
        repo,
        Arc::new(Access::default()),
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    );
    let recorded = RecordedFields::default();
    let _subscriber =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    assert!(service.ingest(&incoming()).await.is_err());
    let fields = recorded.0.lock().unwrap();
    assert!(
        fields.contains(&"otel.status_code=ERROR".to_owned()),
        "{fields:?}"
    );
    // The report can carry payload or database values.
    assert!(
        !fields
            .iter()
            .any(|field| field.contains("page unavailable")),
        "{fields:?}"
    );
}

#[tokio::test]
async fn coarse_candidates_are_rechecked_before_access_or_admission() {
    let repo = Arc::new(Repo::default());
    let mut configs: Vec<_> = (0..5).map(|_| configuration()).collect();
    configs[0].enabled = false;
    configs[1].activated_at = Utc::now() + chrono::Duration::days(1);
    configs[2].filters =
        serde_json::from_value(json!([{"events":["document.updated"],"ids":[]}])).unwrap();
    configs[3].owner = Owner::Team(generate_uuid_v7());
    configs[4].owner =
        Owner::from_principal_str("bot|01900000-0000-7000-8000-000000000004").unwrap();
    repo.0.lock().unwrap().configurations = configs;
    let access = Arc::new(Access::default());
    let service = EventAdmissionService::new(
        repo,
        access.clone(),
        Arc::new(Delegates::default()),
        100.try_into().unwrap(),
    );
    assert_eq!(
        service.ingest(&incoming()).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    assert!(access.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn permanent_rejections_do_not_query_candidates() {
    let repo = Arc::new(Repo::default());
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    );
    let mut event = incoming();
    event.schema_version = 2;
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Rejected(EventRejection::UnsupportedSchema)
    );
    event.schema_version = 1;
    let super::super::super::event_trigger::EventPayload::Document(ref mut payload) = event.payload
    else {
        unreachable!()
    };
    *payload = serde_json::from_value(json!({"event_type":"document.updated", "metadata": {
        "document_id":generate_uuid_v7(),"share_permission_updated":false,
        "actor":"guest|01900000-0000-7000-8000-000000000004",
        "actor_user_id":"macro|event-actor@macro.com", "owner":"macro|event-actor@macro.com"
    }}))
    .unwrap();
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Rejected(EventRejection::UnsafeAttribution)
    );
    assert!(repo.0.lock().unwrap().pages.is_empty());
}

#[tokio::test]
async fn denied_and_mismatched_receipts_skip_but_unavailable_access_defers_intake() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations.push(configuration());
    let access = Arc::new(Access::default());
    let service = EventAdmissionService::new(
        repo.clone(),
        access.clone(),
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    );
    *access.denied.lock().unwrap() = true;
    assert_eq!(
        service.ingest(&incoming()).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    *access.denied.lock().unwrap() = false;
    *access.override_receipt.lock().unwrap() =
        Some(capability(user(), &incoming().normalize().unwrap()));
    assert_eq!(
        service.ingest(&incoming()).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    *access.unavailable.lock().unwrap() = true;
    assert!(service.ingest(&incoming()).await.is_err());
    assert!(repo.0.lock().unwrap().pending.is_empty());
}

#[tokio::test]
async fn mentions_mail_and_calls_only_admit_their_recipient_even_when_others_have_access() {
    use crate::event_trigger::{EventPayload, MessageFact};
    for name in [
        "channel.mentioned",
        "email.message_received",
        "call.started",
        "call.ended",
    ] {
        let owner = user();
        let mut subscribed = configuration();
        subscribed.filters = serde_json::from_value(json!([{"events":[name]}])).unwrap();
        let mut other = subscribed.clone();
        other.action_id = generate_uuid_v7();
        other.owner = Owner::User(MacroUserIdStr::parse_from_str("macro|other@macro.com").unwrap());
        let action_id = subscribed.action_id;
        let repo = Arc::new(Repo::default());
        repo.0.lock().unwrap().configurations = vec![subscribed, other];
        repo.0
            .lock()
            .unwrap()
            .configurations
            .sort_by_key(|c| c.action_id);
        let access = Arc::new(Access::default());
        let service = EventAdmissionService::new(
            repo.clone(),
            access.clone(),
            Arc::new(Delegates::default()),
            10.try_into().unwrap(),
        );
        let id = generate_uuid_v7();
        let payload = match name {
            "email.message_received" => EventPayload::Email(serde_json::from_value(json!({
                "event_type":"email.message_received", "metadata": {
                    "link_id": id, "owner": owner, "message_id": id, "thread_id": id,
                    "provider_message_id": "message", "provider_thread_id": "thread",
                    "is_new_thread": true, "to_emails": [], "attachment_count": 0, "is_spam_or_trash": false
                }
            })).unwrap()),
            "call.started" => EventPayload::Call(serde_json::from_value(json!({
                "event_type":"call.started", "metadata": {
                    "call_id": id, "channel_id": null, "created_by": owner,
                    "created_at": Utc::now(), "recording_enabled": false
                }
            })).unwrap()),
            "call.ended" => EventPayload::Call(serde_json::from_value(json!({
                "event_type":"call.record_archived", "metadata": {
                    "call_id": id, "channel_id": null, "created_by": "macro|host@macro.com",
                    "started_at": Utc::now(), "ended_at": Utc::now(), "duration_ms": 1_000,
                    "participant_count": 2, "participants": ["macro|host@macro.com", owner],
                    "has_recording": false, "archive_reason": "last_participant_left"
                }
            })).unwrap()),
            _ => EventPayload::Message(MessageFact::Mentioned(
                serde_json::from_value(json!({
                    "parent": {"type":"channel", "id": id}, "message_id": id, "root_id": id,
                    "sender": "macro|sender@macro.com", "content":"", "created_at": Utc::now(),
                    "mentioned": {"entity_type":"user", "entity_id": owner}
                }))
                .unwrap(),
            )),
        };
        let event = IncomingEvent {
            event_id: generate_uuid_v7(),
            schema_version: 1,
            routine_id: None,
            cascade: None,
            agent_correlation_id: None,
            payload,
        };
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
        assert_eq!(repo.0.lock().unwrap().pending[0].action_id, action_id);
        assert_eq!(*access.calls.lock().unwrap(), vec![owner]);
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
    }
}

fn github_delivery(conclusion: &str, sender_type: &str) -> IncomingEvent {
    let body = json!({
        "action": "completed",
        "installation": { "id": 77 },
        "repository": { "id": 42, "full_name": "macro-inc/macro", "url": "https://api.github.com/x" },
        "sender": { "login": "octocat", "type": sender_type },
        "workflow_run": { "name": "CI", "conclusion": conclusion },
    });
    let delivery = github_core::models::GithubWebhookReceived::from_delivery(
        Some("delivery".to_owned()),
        "workflow_run".to_owned(),
        &body,
    )
    .unwrap();
    IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: crate::event_trigger::EventPayload::Github(
            github_core::broker::GithubWebhookTopicEvent::Received(delivery),
        ),
    }
}

fn failed_ci_routine() -> EventActionConfiguration {
    EventActionConfiguration {
        filters: serde_json::from_value(json!([{
            "events": ["github"],
            "github": {
                "events": ["workflow_run"],
                "actions": ["completed"],
                "repositories": ["Macro-Inc/macro"],
            },
            "match": [
                { "path": ["workflow_run", "name"], "equals": "CI" },
                { "path": ["workflow_run", "conclusion"], "equals": "failure" },
            ],
        }]))
        .unwrap(),
        ..configuration()
    }
}

#[tokio::test]
async fn github_deliveries_run_routines_whose_selector_and_payload_match() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![failed_ci_routine()];
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    );

    for (event, inserted) in [
        (github_delivery("success", "User"), 0),
        (github_delivery("failure", "Bot"), 0),
        (github_delivery("failure", "User"), 1),
    ] {
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted }
        );
    }
    let pending = &repo.0.lock().unwrap().pending;
    assert!(matches!(
        pending[0].event.source(),
        EventSource::Github(delivery) if delivery.installation_id == 77
    ));
}

#[tokio::test]
async fn github_deliveries_need_a_claim_to_the_installation() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![failed_ci_routine()];
    let access = Arc::new(Access::default());
    *access.denied.lock().unwrap() = true;
    let service = EventAdmissionService::new(
        repo.clone(),
        access,
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    );

    assert_eq!(
        service
            .ingest(&github_delivery("failure", "User"))
            .await
            .unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
}

#[tokio::test]
async fn subscribed_github_events_admit_once_and_keep_the_payload_for_the_agent() {
    let registration: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../../integrations/github/app-webhooks.json"
    ))
    .unwrap();
    for name in registration["default_events"].as_array().unwrap() {
        let name = name.as_str().unwrap();
        let repo = Arc::new(Repo::default());
        repo.0.lock().unwrap().configurations = vec![EventActionConfiguration {
            filters: serde_json::from_value(json!([{
                "events": ["github"],
                "github": { "events": [name], "repositories": ["example/repository"] },
                "match": [{ "path": ["ref"], "equals": "refs/heads/main" }],
            }]))
            .unwrap(),
            ..configuration()
        }];
        let access = Arc::new(Access::default());
        let service = EventAdmissionService::new(
            repo.clone(),
            access.clone(),
            Arc::new(Delegates::default()),
            10.try_into().unwrap(),
        );
        let delivery = github_core::models::GithubWebhookReceived::from_delivery(
            Some(format!("delivery-{name}")),
            name.to_owned(),
            &json!({
                "installation": { "id": 77 },
                "repository": { "id": 42, "full_name": "example/repository" },
                "ref": "refs/heads/main",
            }),
        )
        .unwrap();
        let event = IncomingEvent {
            event_id: generate_uuid_v7(),
            schema_version: 1,
            routine_id: None,
            cascade: None,
            agent_correlation_id: None,
            payload: crate::event_trigger::EventPayload::Github(
                github_core::broker::GithubWebhookTopicEvent::Received(delivery),
            ),
        };

        *access.denied.lock().unwrap() = true;
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 },
            "{name} must require an installation claim",
        );
        *access.denied.lock().unwrap() = false;
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 },
            "{name} must reach its matching routine",
        );
        // Replaying the same Kafka record must not run the routine twice.
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 },
        );
        let pending = &repo.0.lock().unwrap().pending;
        assert_eq!(pending.len(), 1);
        assert!(matches!(
            pending[0].event.source(),
            EventSource::Github(delivery)
                if delivery.installation_id == 77
                    && delivery.event == name
                    && delivery.payload.as_ref().unwrap()["ref"] == "refs/heads/main"
        ));
    }
}

fn received(owner: &MacroUserIdStr<'static>, link_id: Uuid) -> IncomingEvent {
    let id = generate_uuid_v7();
    IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: crate::event_trigger::EventPayload::Email(
            serde_json::from_value(json!({
                "event_type":"email.message_received", "metadata": {
                    "link_id": link_id, "owner": owner, "message_id": id, "thread_id": id,
                    "provider_message_id": "message", "provider_thread_id": "thread",
                    "is_new_thread": true, "to_emails": [], "attachment_count": 0,
                    "is_spam_or_trash": false
                }
            }))
            .unwrap(),
        ),
    }
}

fn mail_routine(owner: &MacroUserIdStr<'static>) -> EventActionConfiguration {
    EventActionConfiguration {
        owner: Owner::User(owner.clone()),
        filters: serde_json::from_value(json!([{"events":["email.message_received"]}])).unwrap(),
        ..configuration()
    }
}

fn account(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

#[tokio::test]
async fn mail_into_a_delegated_inbox_reaches_the_routines_of_who_reads_it() {
    let team_inbox = account("team-inbox@macro.com");
    let reader = account("reader@macro.com");
    let stranger = account("stranger@macro.com");
    let (shared, private) = (generate_uuid_v7(), generate_uuid_v7());
    let routines = [
        mail_routine(&reader),
        mail_routine(&stranger),
        mail_routine(&team_inbox),
    ];
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = routines.to_vec();
    let access = Arc::new(Access::default());
    let delegates = Arc::new(Delegates::default());
    delegates
        .edges
        .lock()
        .unwrap()
        .push((team_inbox.clone(), shared, reader.clone()));
    let service = EventAdmissionService::new(
        repo.clone(),
        access.clone(),
        delegates.clone(),
        1.try_into().unwrap(),
    );

    // The reader's routine runs on the team inbox's mail, as the owner's does.
    let into_shared = received(&team_inbox, shared);
    assert_eq!(
        service.ingest(&into_shared).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 2 }
    );
    // Candidates page in id order, and v7 ids made in one millisecond aren't
    // ordered: compare as sets.
    let mut admitted: Vec<_> = repo
        .0
        .lock()
        .unwrap()
        .pending
        .iter()
        .map(|run| run.action_id)
        .collect();
    admitted.sort();
    let mut expected = vec![routines[0].action_id, routines[2].action_id];
    expected.sort();
    assert_eq!(admitted, expected);
    // A delegation is never an access grant: the reader is still checked.
    let mut checked = access.calls.lock().unwrap().clone();
    checked.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
    assert_eq!(checked, vec![reader.clone(), team_inbox.clone()]);
    // One lookup per event, however many candidates page through.
    assert_eq!(
        *delegates.calls.lock().unwrap(),
        vec![(team_inbox.clone(), shared)]
    );

    // Delegation is per inbox: the account's other inbox stays its own.
    assert_eq!(
        service
            .ingest(&received(&team_inbox, private))
            .await
            .unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert_eq!(repo.0.lock().unwrap().pending.len(), 3);
}

#[tokio::test]
async fn delegations_are_read_only_for_mail_another_owner_could_receive() {
    let owner = user();
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![mail_routine(&owner)];
    let delegates = Arc::new(Delegates::default());
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        delegates.clone(),
        10.try_into().unwrap(),
    );
    // The owner's own mail needs no lookup, nor does any other event.
    assert_eq!(
        service
            .ingest(&received(&owner, generate_uuid_v7()))
            .await
            .unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    repo.0.lock().unwrap().configurations = vec![configuration()];
    assert_eq!(
        service.ingest(&incoming()).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert!(delegates.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn unreadable_delegations_defer_intake_until_redelivery() {
    let team_inbox = account("team-inbox@macro.com");
    let reader = user();
    let link = generate_uuid_v7();
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations = vec![mail_routine(&reader)];
    let delegates = Arc::new(Delegates::default());
    delegates
        .edges
        .lock()
        .unwrap()
        .push((team_inbox.clone(), link, reader.clone()));
    *delegates.unavailable.lock().unwrap() = true;
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        delegates.clone(),
        10.try_into().unwrap(),
    );
    let event = received(&team_inbox, link);
    assert!(service.ingest(&event).await.is_err());
    assert!(repo.0.lock().unwrap().pending.is_empty());
    *delegates.unavailable.lock().unwrap() = false;
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
}

const BOT: &str = "bot|01900000-0000-7000-8000-000000000004";

/// A document edit by an agent, for `on_behalf_of` when it names someone.
fn agent_update(on_behalf_of: Option<&str>) -> IncomingEvent {
    let mut metadata = json!({
        "document_id": generate_uuid_v7(), "owner": "macro|event-actor@macro.com",
        "actor": BOT, "share_permission_updated": false
    });
    if let Some(user) = on_behalf_of {
        metadata["on_behalf_of"] = json!(user);
    }
    IncomingEvent {
        payload: super::super::super::event_trigger::EventPayload::Document(
            serde_json::from_value(json!({"event_type": "document.updated", "metadata": metadata}))
                .unwrap(),
        ),
        ..incoming()
    }
}

fn service_for(
    repo: &Arc<Repo>,
    budget: AutomatedRunBudget,
) -> EventAdmissionService<Repo, Access, Delegates> {
    EventAdmissionService::new(
        repo.clone(),
        Arc::new(Access::default()),
        Arc::new(Delegates::default()),
        10.try_into().unwrap(),
    )
    .with_automated_budget(budget)
}

#[tokio::test]
async fn an_agents_change_starts_routines_unless_it_worked_for_their_owner() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations.push(configuration());
    let service = service_for(&repo, AutomatedRunBudget::DEFAULT);
    // An autonomous agent, and one working for someone else.
    for for_whom in [None, Some("macro|someone-else@macro.com")] {
        assert_eq!(
            service.ingest(&agent_update(for_whom)).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 },
            "{for_whom:?}"
        );
    }
    // An agent working for the routine's owner, a routine's agent step among
    // them, never starts the owner's routines.
    let owner = user();
    assert_eq!(
        service
            .ingest(&agent_update(Some(owner.as_ref())))
            .await
            .unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    assert_eq!(repo.0.lock().unwrap().pending.len(), 2);
}

#[tokio::test]
async fn a_routines_write_starts_other_routines_but_never_itself() {
    let repo = Arc::new(Repo::default());
    let writer = configuration();
    let other = configuration();
    repo.0.lock().unwrap().configurations = vec![writer.clone(), other.clone()];
    let service = service_for(&repo, AutomatedRunBudget::DEFAULT);
    let event = IncomingEvent {
        routine_id: Some(writer.action_id),
        cascade: None,
        agent_correlation_id: None,
        ..incoming()
    };
    assert_eq!(
        service.ingest(&event).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    let pending = &repo.0.lock().unwrap().pending;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].action_id, other.action_id);
}

#[tokio::test]
async fn automated_changes_stop_starting_a_routine_once_it_used_its_budget() {
    let repo = Arc::new(Repo::default());
    let routine = configuration();
    repo.0.lock().unwrap().configurations.push(routine.clone());
    let budget = AutomatedRunBudget {
        runs: 3,
        window: chrono::Duration::hours(1),
    };
    let service = service_for(&repo, budget);
    // Two routines' agents setting each other off look, to each routine, like
    // a stream of agents' changes.
    for _ in 0..3 {
        assert_eq!(
            service.ingest(&agent_update(None)).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
    }
    for _ in 0..2 {
        assert_eq!(
            service.ingest(&agent_update(None)).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
        let stamped = IncomingEvent {
            routine_id: Some(generate_uuid_v7()),
            cascade: None,
            agent_correlation_id: None,
            ..incoming()
        };
        assert_eq!(
            service.ingest(&stamped).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
    }
    // A person's change always starts it.
    assert_eq!(
        service.ingest(&incoming()).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert_eq!(repo.0.lock().unwrap().pending.len(), 4);
}

#[tokio::test]
async fn the_budget_counts_only_runs_inside_its_window() {
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations.push(configuration());
    // Events published two hours ago, against a one-hour window.
    let old = |event: IncomingEvent| IncomingEvent {
        event_id: macro_uuid::Uuid::from_u128(
            (u128::try_from((Utc::now() - chrono::Duration::hours(2)).timestamp_millis()).unwrap()
                << 80)
                | (0x7 << 76)
                | (0b10 << 62)
                | u128::from(rand_suffix()),
        ),
        ..event
    };
    let budget = AutomatedRunBudget {
        runs: 1,
        window: chrono::Duration::hours(1),
    };
    let service = service_for(&repo, budget);
    // Activation must precede the events, a day before is fine.
    assert_eq!(
        service.ingest(&old(agent_update(None))).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert_eq!(
        service.ingest(&agent_update(None)).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 1 }
    );
    assert_eq!(
        service.ingest(&agent_update(None)).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
}

/// Distinct low bits for hand-built event ids.
fn rand_suffix() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

mod cascades {
    use super::*;
    use crate::cascade::{BlockReason, CascadeLimits, CascadeVia, RunsPerHour};
    use agent_attribution::Cascade;

    /// An event a run of `routines`' last made, in a chain through them all.
    fn stamped(routines: &[Uuid]) -> (IncomingEvent, Cascade) {
        let mut cascade = Cascade::root(generate_uuid_v7(), routines[0]);
        for routine in &routines[1..] {
            cascade = cascade.child(generate_uuid_v7(), *routine).unwrap();
        }
        (
            IncomingEvent {
                cascade: Some(cascade),
                ..incoming()
            },
            cascade,
        )
    }

    fn service(
        repo: &Arc<Repo>,
        limits: CascadeLimits,
    ) -> EventAdmissionService<Repo, Access, Delegates> {
        EventAdmissionService::new(
            repo.clone(),
            Arc::new(Access::default()),
            Arc::new(Delegates::default()),
            10.try_into().unwrap(),
        )
        .with_limits(limits)
    }

    fn routines(repo: &Arc<Repo>, count: usize) -> Vec<EventActionConfiguration> {
        let configurations: Vec<_> = (0..count).map(|_| configuration()).collect();
        repo.0.lock().unwrap().configurations = configurations.clone();
        configurations
    }

    #[tokio::test]
    async fn a_run_s_change_never_restarts_its_own_routine_and_records_nothing() {
        let repo = Arc::new(Repo::default());
        let [a] = routines(&repo, 1).try_into().unwrap();
        let (event, _) = stamped(&[a.action_id]);
        assert_eq!(
            service(&repo, CascadeLimits::DEFAULT)
                .ingest(&event)
                .await
                .unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
        let state = repo.0.lock().unwrap();
        assert!(state.pending.is_empty() && state.blocked.is_empty());
    }

    #[tokio::test]
    async fn a_run_s_change_starts_another_routine_as_its_child() {
        let repo = Arc::new(Repo::default());
        let [a, b] = routines(&repo, 2).try_into().unwrap();
        let (event, from_a) = stamped(&[a.action_id]);
        assert_eq!(
            service(&repo, CascadeLimits::DEFAULT)
                .ingest(&event)
                .await
                .unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
        let state = repo.0.lock().unwrap();
        assert_eq!(state.pending.len(), 1);
        assert_eq!(state.pending[0].action_id, b.action_id);
        assert_eq!(state.lineage.len(), 1);
        assert_eq!(state.lineage[0].1.parent_run_id, from_a.run_id);
        assert_eq!(state.lineage[0].1.cascade_id, from_a.id);
    }

    #[tokio::test]
    async fn a_to_b_to_a_is_refused_at_the_repeat_with_a_record() {
        let repo = Arc::new(Repo::default());
        let [a, b] = routines(&repo, 2).try_into().unwrap();
        // B's run, started by A's, makes a change A watches (and B too).
        let (event, from_b) = stamped(&[a.action_id, b.action_id]);
        assert_eq!(
            service(&repo, CascadeLimits::DEFAULT)
                .ingest(&event)
                .await
                .unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
        let state = repo.0.lock().unwrap();
        assert!(state.pending.is_empty());
        assert_eq!(state.blocked.len(), 1);
        let refused = &state.blocked[0];
        assert_eq!(refused.action_id, a.action_id);
        assert_eq!(refused.reason, BlockReason::Cycle);
        assert_eq!(refused.via, CascadeVia::Event);
        assert_eq!(refused.parent.unwrap().parent_run_id, from_b.run_id);
        assert_eq!(refused.limit, None);
    }

    #[tokio::test]
    async fn a_longer_cycle_is_refused_and_others_in_the_event_still_run() {
        let repo = Arc::new(Repo::default());
        let [a, b, c, d] = routines(&repo, 4).try_into().unwrap();
        let (event, _) = stamped(&[a.action_id, b.action_id, c.action_id]);
        assert_eq!(
            service(&repo, CascadeLimits::DEFAULT)
                .ingest(&event)
                .await
                .unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
        let state = repo.0.lock().unwrap();
        assert_eq!(state.pending[0].action_id, d.action_id);
        let mut refused: Vec<_> = state
            .blocked
            .iter()
            .map(|b| (b.action_id, b.reason))
            .collect();
        refused.sort();
        let mut expected = vec![
            (a.action_id, BlockReason::Cycle),
            (b.action_id, BlockReason::Cycle),
        ];
        expected.sort();
        assert_eq!(refused, expected);
    }

    #[tokio::test]
    async fn a_chain_past_its_depth_is_refused() {
        let repo = Arc::new(Repo::default());
        let [a, b, c] = routines(&repo, 3).try_into().unwrap();
        let limits = CascadeLimits {
            max_depth: 1,
            ..CascadeLimits::DEFAULT
        };
        // A (depth 0) → B (depth 1): B's change can't start C at depth 2.
        let (event, _) = stamped(&[a.action_id, b.action_id]);
        repo.0.lock().unwrap().configurations = vec![c.clone()];
        assert_eq!(
            service(&repo, limits).ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
        let state = repo.0.lock().unwrap();
        assert_eq!(state.blocked.len(), 1);
        assert_eq!(state.blocked[0].reason, BlockReason::Depth);
        assert_eq!(state.blocked[0].limit, Some(1));
    }

    #[tokio::test]
    async fn one_run_starts_at_most_its_fan_out() {
        let repo = Arc::new(Repo::default());
        let [a, b] = routines(&repo, 2).try_into().unwrap();
        repo.0.lock().unwrap().configurations = vec![b.clone()];
        let limits = CascadeLimits {
            max_fan_out: 2,
            ..CascadeLimits::DEFAULT
        };
        let (_, from_a) = stamped(&[a.action_id]);
        let service = service(&repo, limits);
        for expected in [1, 1, 0, 0] {
            let event = IncomingEvent {
                cascade: Some(from_a),
                ..incoming()
            };
            assert_eq!(
                service.ingest(&event).await.unwrap(),
                EventIngestionResult::Admitted { inserted: expected }
            );
        }
        let state = repo.0.lock().unwrap();
        assert_eq!(state.pending.len(), 2);
        assert_eq!(state.blocked.len(), 2);
        assert!(
            state
                .blocked
                .iter()
                .all(|b| b.reason == BlockReason::FanOut)
        );
    }

    #[tokio::test]
    async fn a_diamond_is_not_a_cycle() {
        let repo = Arc::new(Repo::default());
        let [a, b, c] = routines(&repo, 3).try_into().unwrap();
        repo.0.lock().unwrap().configurations = vec![b.clone()];
        let service = service(&repo, CascadeLimits::DEFAULT);
        // A → B, and A → C → B.
        for path in [vec![a.action_id], vec![a.action_id, c.action_id]] {
            let (event, _) = stamped(&path);
            assert_eq!(
                service.ingest(&event).await.unwrap(),
                EventIngestionResult::Admitted { inserted: 1 }
            );
        }
        assert!(repo.0.lock().unwrap().blocked.is_empty());
    }

    #[tokio::test]
    async fn a_routine_that_takes_only_people_s_changes_skips_the_rest_silently() {
        let repo = Arc::new(Repo::default());
        let mut never = configuration();
        never.automated_runs = Some(crate::cascade::AutomatedRuns::Never);
        repo.0.lock().unwrap().configurations = vec![never];
        let service = service(&repo, CascadeLimits::DEFAULT);
        let (stamped, _) = stamped(&[generate_uuid_v7()]);
        for event in [agent_update(None), stamped] {
            assert_eq!(
                service.ingest(&event).await.unwrap(),
                EventIngestionResult::Admitted { inserted: 0 }
            );
        }
        assert!(repo.0.lock().unwrap().blocked.is_empty());
        assert_eq!(
            service.ingest(&incoming()).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
    }

    #[tokio::test]
    async fn a_routine_s_own_hourly_limit_replaces_the_default_and_refusals_are_recorded() {
        let repo = Arc::new(Repo::default());
        let mut routine = configuration();
        routine.automated_runs = Some(crate::cascade::AutomatedRuns::PerHour {
            runs: RunsPerHour::new(1).unwrap(),
        });
        repo.0.lock().unwrap().configurations = vec![routine.clone()];
        let service = service(&repo, CascadeLimits::DEFAULT);
        let expected = [1, 0];
        for inserted in expected {
            assert_eq!(
                service.ingest(&agent_update(None)).await.unwrap(),
                EventIngestionResult::Admitted { inserted }
            );
        }
        let state = repo.0.lock().unwrap();
        assert_eq!(state.blocked.len(), 1);
        assert_eq!(state.blocked[0].reason, BlockReason::AutomatedBudget);
        assert_eq!(state.blocked[0].limit, Some(1));
        // An unstamped agent's change names no run.
        assert_eq!(state.blocked[0].parent, None);
    }

    struct Sessions(SessionCause);

    #[async_trait::async_trait]
    impl CorrelationCascades for Sessions {
        async fn session_cause(&self, _: Uuid) -> Result<SessionCause, Report> {
            Ok(self.0)
        }
    }

    /// An agent's unstamped change for the routine's owner: its session's
    /// stored cascade decides. A routine run's session is that run's own
    /// write (silent) or its chain's; a person's request starts the routine
    /// (and pays its hourly budget); no known session, or no invocation,
    /// stays an own write.
    #[tokio::test]
    async fn an_unstamped_agent_change_for_the_owner_resolves_through_its_session() {
        let owner = user();
        let for_owner = |correlation: Option<Uuid>| IncomingEvent {
            agent_correlation_id: correlation,
            ..agent_update(Some(owner.as_ref()))
        };
        let run = |routine: Uuid| Cascade::root(generate_uuid_v7(), routine);
        let cases = |a: Uuid, other: Uuid| {
            vec![
                (Some(generate_uuid_v7()), SessionCause::Person, 1),
                (Some(generate_uuid_v7()), SessionCause::Run(run(a)), 0),
                (Some(generate_uuid_v7()), SessionCause::Run(run(other)), 1),
                (Some(generate_uuid_v7()), SessionCause::Unknown, 0),
                (None, SessionCause::Person, 0),
            ]
        };
        let probe = configuration();
        for (correlation, cause, inserted) in cases(probe.action_id, generate_uuid_v7()) {
            let repo = Arc::new(Repo::default());
            repo.0.lock().unwrap().configurations = vec![probe.clone()];
            let service = service(&repo, CascadeLimits::DEFAULT)
                .with_session_cascades(Arc::new(Sessions(cause)));
            assert_eq!(
                service.ingest(&for_owner(correlation)).await.unwrap(),
                EventIngestionResult::Admitted { inserted },
                "{cause:?} {correlation:?}"
            );
        }
    }

    /// An agent working on its owner's request, in a session no run stamped,
    /// still pays the routine's hourly budget: it never loops unbounded.
    #[tokio::test]
    async fn a_person_s_agent_session_pays_the_hourly_budget() {
        let owner = user();
        let for_owner = || IncomingEvent {
            agent_correlation_id: Some(generate_uuid_v7()),
            ..agent_update(Some(owner.as_ref()))
        };
        let repo = Arc::new(Repo::default());
        let mut routine = configuration();
        routine.automated_runs = Some(crate::cascade::AutomatedRuns::PerHour {
            runs: RunsPerHour::new(2).unwrap(),
        });
        repo.0.lock().unwrap().configurations = vec![routine];
        let service = service(&repo, CascadeLimits::DEFAULT)
            .with_session_cascades(Arc::new(Sessions(SessionCause::Person)));
        for inserted in [1, 1, 0] {
            assert_eq!(
                service.ingest(&for_owner()).await.unwrap(),
                EventIngestionResult::Admitted { inserted }
            );
        }
        let state = repo.0.lock().unwrap();
        assert_eq!(state.blocked.len(), 1);
        assert_eq!(state.blocked[0].reason, BlockReason::AutomatedBudget);
    }

    /// A redelivered event the routine already took, now at its budget, is
    /// skipped silently: no "Not started" record for a run that started.
    #[tokio::test]
    async fn a_redelivered_admitted_event_at_the_budget_is_not_refused() {
        let repo = Arc::new(Repo::default());
        let mut routine = configuration();
        routine.automated_runs = Some(crate::cascade::AutomatedRuns::PerHour {
            runs: RunsPerHour::new(1).unwrap(),
        });
        repo.0.lock().unwrap().configurations = vec![routine];
        let service = service(&repo, CascadeLimits::DEFAULT);
        let event = agent_update(None);
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 1 }
        );
        assert_eq!(
            service.ingest(&event).await.unwrap(),
            EventIngestionResult::Admitted { inserted: 0 }
        );
        assert!(repo.0.lock().unwrap().blocked.is_empty());
    }
}
