//! A notified-feed insert is evaluated against the list's filters scoped to
//! the inserted row's own kind (`feed-insert-rows.ts` in the web app): its
//! own filter kept, every other kind excluded. Home's Signal filters name
//! kinds the engine cannot evaluate, so the whole filter is unsupported, but
//! its document and channel filters alone are.

use super::*;
use serde_json::{Map, Value, json};

const OWN_FILTERS: [&str; 11] = [
    "calendarEventFilter",
    "documentFilter",
    "projectFilter",
    "chatFilter",
    "emailFilter",
    "channelFilter",
    "channelThreadFilter",
    "callFilter",
    "crmCompanyFilter",
    "foreignEntityFilter",
    "initiativeFilter",
];

fn active() -> Value {
    json!({"or":{
        "left":{"literal":{"notificationState":"UNSEEN"}},
        "right":{"literal":{"notificationState":"SEEN"}}
    }})
}

fn active_since() -> Value {
    json!({"and":{
        "left": active(),
        "right":{"literal":{"updatedAt":{"gte":"2026-11-15T00:00:00.000Z"}}}
    }})
}

/// Home's Signal tab filters, as the web app sends them.
fn home_signal() -> Value {
    let nil = uuid::Uuid::nil().to_string();
    json!({
        "calendarEventFilter": active(),
        "documentFilter": active_since(),
        "projectFilter": active_since(),
        "initiativeFilter": active(),
        "chatFilter": active_since(),
        "emailFilter": {"tree":{"and":{
            "left":{"literal":{"inboxVisible":true}},
            "right":{"literal":{"importance":true}}
        }}},
        "channelFilter": {"and":{
            "left": active(),
            "right":{"literal":{"isParticipant":true}}
        }},
        "channelThreadFilter": {"and":{
            "left": active(),
            "right":{"literal":{"participant":"macro|viewer@example.com"}}
        }},
        "callFilter": {"literal":{"callId":nil}},
        "crmCompanyFilter": {"literal":{"id":nil}},
        "foreignEntityFilter": {"and":{
            "left":{"literal":{"foreignEntitySource":"github_pull_request"}},
            "right":{"literal":{"includesMe":true}}
        }},
        "agentSessionFilter": {"literal":{"id":nil}}
    })
}

/// The web app's scoping: every default kind excluded by a nil id, the
/// opt-in kinds left out, and `own` keeping the list's filter.
fn scoped(filters: &Value, own: &str) -> Value {
    let nil = uuid::Uuid::nil().to_string();
    let mut scoped: Map<String, Value> = json!({
        "calendarEventFilter": {"literal":{"id":nil}},
        "documentFilter": {"literal":{"id":nil}},
        "projectFilter": {"literal":{"projectIdSelf":nil}},
        "chatFilter": {"literal":{"chatId":nil}},
        "emailFilter": {"tree":{"literal":{"threadId":nil}}},
        "channelFilter": {"literal":{"channelId":nil}},
        "channelThreadFilter": {"literal":{"threadId":nil}},
        "callFilter": {"literal":{"callId":nil}},
        "crmCompanyFilter": {"literal":{"id":nil}},
        "foreignEntityFilter": {"literal":{"id":nil}}
    })
    .as_object()
    .cloned()
    .unwrap();
    match filters.get(own) {
        Some(filter) => scoped.insert(own.to_owned(), filter.clone()),
        None => scoped.remove(own),
    };
    Value::Object(scoped)
}

fn supported(filters: Value) -> bool {
    matches!(
        compile_current_filter_request(filters, "UPDATED_AT", "DESC", 1).unwrap(),
        SoupFilterCompileOutcome::Supported(_)
    )
}

#[test]
fn home_signal_filters_evaluate_only_scoped_to_one_kind() {
    let home = home_signal();
    assert!(!supported(home.clone()));

    let evaluated: Vec<&str> = OWN_FILTERS
        .into_iter()
        .filter(|own| supported(scoped(&home, own)))
        .collect();
    assert_eq!(
        evaluated,
        [
            "documentFilter",
            "projectFilter",
            "chatFilter",
            "channelFilter",
            "callFilter",
            "crmCompanyFilter",
        ],
    );
}
