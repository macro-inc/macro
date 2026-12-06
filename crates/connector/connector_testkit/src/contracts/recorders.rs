//! The `Events` and `Audit` contract.

use connector_core::model::{
    Account, AccountId, AuditEntry, Connection, ConnectionId, Event, MacroUserId, ProviderId,
    Scope, Status,
};
use connector_core::ports::outbound::{Audit, Events};

use super::support::{WINDOW, user};

/// Published events arrive, in order, as `published` reads them back.
///
/// Panics as `events/in_order`. `published` may also hold events from before
/// the suite: only those after them are checked.
pub async fn events<E: Events + ?Sized>(events: &E, published: &(dyn Fn() -> Vec<Event> + Sync)) {
    const CASE: &str = "in_order";
    let alice = user("events-alice@example.com");
    let bob = user("events-bob@example.com");
    let connection = |who: &MacroUserId, id: &str| Connection {
        id: ConnectionId(id.into()),
        user: who.clone(),
        provider: ProviderId("acme".into()),
        account: Account {
            id: AccountId("acct-1".into()),
            label: "Acme".into(),
        },
        scopes: vec![Scope("read".into())],
        status: Status::Active,
    };
    let sent = vec![
        Event::Connected(connection(&alice, "conn_events_1")),
        Event::StatusChanged {
            user: alice.clone(),
            connection: ConnectionId("conn_events_1".into()),
            status: Status::NeedsReauth,
        },
        Event::Connected(connection(&bob, "conn_events_2")),
        Event::StatusChanged {
            user: alice.clone(),
            connection: ConnectionId("conn_events_1".into()),
            status: Status::Active,
        },
        Event::Disconnected {
            user: alice.clone(),
            connection: ConnectionId("conn_events_1".into()),
        },
    ];

    let before = published().len();
    for event in &sent {
        events.publish(event.clone()).await;
    }
    let arrived = published();
    assert_eq!(
        arrived.get(before..),
        Some(sent.as_slice()),
        "events/{CASE}: published events must arrive once each, in order"
    );
}

/// Recorded entries arrive, in order, as `recorded` reads them back.
///
/// Panics as `audit/in_order`. `recorded` may also hold entries from before
/// the suite: only those after them are checked.
pub async fn audit<A: Audit + ?Sized>(audit: &A, recorded: &(dyn Fn() -> Vec<AuditEntry> + Sync)) {
    const CASE: &str = "in_order";
    let alice = user("audit-alice@example.com");
    let bob = user("audit-bob@example.com");
    let entry = |at: u64, who: &MacroUserId, method: &str, status: u16| AuditEntry {
        at,
        user: who.clone(),
        connection: ConnectionId(format!("conn_audit_{at}")),
        provider: ProviderId("acme".into()),
        method: method.into(),
        host: "api.acme.example.com".into(),
        path: "/v1/search".into(),
        status,
    };
    let sent = vec![
        entry(WINDOW, &alice, "GET", 200),
        entry(WINDOW + 1, &bob, "POST", 201),
        entry(WINDOW + 1, &alice, "DELETE", 404),
        entry(WINDOW, &alice, "GET", 401),
    ];

    let before = recorded().len();
    for e in &sent {
        audit.record(e.clone()).await;
    }
    let arrived = recorded();
    assert_eq!(
        arrived.get(before..),
        Some(sent.as_slice()),
        "audit/{CASE}: recorded entries must arrive once each, in order"
    );
}
