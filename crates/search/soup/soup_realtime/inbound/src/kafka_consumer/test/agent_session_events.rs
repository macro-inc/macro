use entity_kind::Entity;
use {
    agent_session_core::events::AgentSessionLifecycleEvent,
    agent_session_core::events::AgentSessionLifecycleMacroEvent,
};

use super::*;
use soup_realtime_core::{
    models::{SharedAccess, SoupRealtimeMessage},
    ports::{SoupRealtimePublisher, UserAccessExpander},
};

const SESSION_ID: &str = "019a0000-0000-7000-8000-000000000001";

fn person(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{name}@example.com")).expect("valid user id")
}

fn session() -> Entity<'static> {
    EntityType::AgentSession.with_entity_string(SESSION_ID.to_owned())
}

/// A lifecycle event as the harness publishes it, owned by `owner` and
/// prompted by `owner` and `prompter`.
fn lifecycle_event(event_type: &str, extra: serde_json::Value) -> AgentSessionLifecycleEvent {
    let mut metadata = serde_json::json!({
        "identity": {
            "session_id": SESSION_ID,
            "session_name": "Fix the flaky test",
            "bot_id": "019a0000-0000-7000-8000-00000000b07a",
            "bot_name": "Macro",
            "owner_id": "macro|owner@example.com",
            "origin": null,
            "audience": ["macro|owner@example.com", "macro|prompter@example.com"],
            "source": "user"
        }
    });
    if let (Some(metadata), Some(extra)) = (metadata.as_object_mut(), extra.as_object()) {
        metadata.extend(extra.clone());
    }
    serde_json::from_value(serde_json::json!({
        "event_type": event_type,
        "metadata": metadata,
    }))
    .expect("a lifecycle event as published")
}

fn opened() -> AgentSessionLifecycleEvent {
    lifecycle_event(
        "agent_session.opened",
        serde_json::json!({ "model": "claude", "harness": "macro-inmem" }),
    )
}

fn deleted() -> AgentSessionLifecycleEvent {
    lifecycle_event("agent_session.deleted", serde_json::json!({}))
}

#[test]
fn an_opened_session_updates_its_accessors_and_names_its_owner_and_audience() {
    assert_eq!(
        patches_from_agent_session_event(&opened()),
        vec![
            SoupRealtimePatch::for_entity(Patch::Updated(session())).with_named_recipients(vec![
                person("owner"),
                person("prompter"),
                person("owner"),
            ])
        ]
    );
}

#[test]
fn a_deleted_session_is_deleted_for_its_owner_and_audience_only() {
    assert_eq!(
        patches_from_agent_session_event(&deleted()),
        vec![SoupRealtimePatch::only_for(
            Patch::Deleted(session()),
            vec![person("owner"), person("prompter"), person("owner")],
        )]
    );
}

/// Turn, rename and stop facts change list fields the session service's
/// realtime already patches, so the lifecycle topic adds nothing for them.
#[test]
fn other_lifecycle_events_patch_nothing() {
    let turn = serde_json::json!({
        "turn": 0,
        "action_id": "019a0000-0000-7000-8000-0000000000a1",
        "actor": "macro|owner@example.com",
        "announcement_message_id": null,
    });
    let mut turn_ended = turn.clone();
    if let Some(fields) = turn_ended.as_object_mut() {
        fields.insert("stop_reason".to_owned(), "end_turn".into());
        fields.insert("queued_remaining".to_owned(), 0.into());
    }
    for event in [
        lifecycle_event("agent_session.turn_started", turn),
        lifecycle_event("agent_session.turn_ended", turn_ended),
        lifecycle_event("agent_session.renamed", serde_json::json!({})),
        lifecycle_event(
            "agent_session.stopped",
            serde_json::json!({ "reason": "idle", "turn_in_flight": null }),
        ),
    ] {
        assert_eq!(
            patches_from_agent_session_event(&event),
            Vec::new(),
            "{}",
            event.name()
        );
    }
}

/// An audience lookup that finds `accessors`, as it would before a new
/// session's grants are readable (none) or after.
struct Accessors(Vec<MacroUserIdStr<'static>>);

impl UserAccessExpander for Accessors {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        Ok(vec![SharedAccess {
            entities: entities.to_vec(),
            users: self.0.clone(),
        }])
    }

    async fn current_accessors(
        &self,
        _entity: &Entity<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        Ok(self.0.clone())
    }
}

struct RecordingPublisher(Arc<Mutex<Vec<SoupRealtimeMessage>>>);

impl SoupRealtimePublisher for RecordingPublisher {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.0.lock().expect("messages lock").push(message);
        Ok(())
    }
}

/// Consumes `event` with an audience lookup finding `accessors`; returns each
/// user sent a patch, sorted, with what they were sent.
async fn consume(
    event: AgentSessionLifecycleEvent,
    accessors: Vec<MacroUserIdStr<'static>>,
) -> Vec<(String, Patch<Entity<'static>>)> {
    let published = Arc::new(Mutex::new(Vec::new()));
    let service =
        SoupRealtimeServiceImpl::new(Accessors(accessors), RecordingPublisher(published.clone()));
    let event = DeclaredMacroEvent::AgentSessionLifecycleMacroEvent(
        AgentSessionLifecycleMacroEvent::new(event),
    );
    let commits = AtomicUsize::new(0);

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Notified));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
    let mut sent: Vec<_> = published
        .lock()
        .expect("messages lock")
        .iter()
        .map(|message| (message.user_id.to_string(), message.patch.clone()))
        .collect();
    sent.sort_by_key(|(user_id, _)| user_id.clone());
    sent
}

/// A session just created can be consumed before its grants are readable: its
/// owner and prompters still hear of it, once each, and so does anyone else
/// who can already see it.
#[tokio::test]
async fn an_opened_session_reaches_its_owner_once_whatever_the_lookup_finds() {
    let updated = Patch::Updated(session());

    assert_eq!(
        consume(opened(), Vec::new()).await,
        vec![
            ("macro|owner@example.com".to_owned(), updated.clone()),
            ("macro|prompter@example.com".to_owned(), updated.clone()),
        ]
    );
    assert_eq!(
        consume(opened(), vec![person("owner"), person("teammate")]).await,
        vec![
            ("macro|owner@example.com".to_owned(), updated.clone()),
            ("macro|prompter@example.com".to_owned(), updated.clone()),
            ("macro|teammate@example.com".to_owned(), updated),
        ]
    );
}

/// The deletion reaches the owner and prompters it names, never anyone the
/// lookup finds.
#[tokio::test]
async fn a_deleted_session_reaches_only_its_owner_and_audience() {
    let removed = Patch::Deleted(session());

    assert_eq!(
        consume(deleted(), vec![person("teammate")]).await,
        vec![
            ("macro|owner@example.com".to_owned(), removed.clone()),
            ("macro|prompter@example.com".to_owned(), removed),
        ]
    );
}
