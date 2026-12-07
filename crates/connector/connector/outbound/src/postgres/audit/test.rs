use connector_core::model::{AuditEntry, ConnectionId, MacroUserId, ProviderId};
use connector_core::ports::outbound::Audit;
use connector_testkit::Canaries;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use super::{AUDIT_TARGET, PgAudit, outcome};

fn entry(connection: &str, agent: Option<Uuid>, jti: Option<Uuid>) -> AuditEntry {
    AuditEntry {
        at: 1_700_000_000,
        user: MacroUserId::try_from_email("ada@example.com").expect("a user"),
        connection: ConnectionId(connection.to_owned()),
        provider: ProviderId("linear".to_owned()),
        method: "GET".to_owned(),
        host: "api.linear.app".to_owned(),
        path: "/secret-path/ada@example.com".to_owned(),
        status: 200,
        agent_id: agent,
        routine_id: None,
        token_id: jti,
    }
}

/// The lines of the audit events naming `connection`.
fn events(canaries: &Canaries, connection: &str) -> Vec<String> {
    canaries
        .logged()
        .into_iter()
        .filter(|l| l.contains(&format!("event INFO {AUDIT_TARGET}:")))
        .filter(|l| l.contains(&format!("connection_id={connection}")))
        .collect()
}

// A database that doesn't answer: the event comes first, whatever the insert
// does.
fn unreachable_pool() -> sqlx::PgPool {
    PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("postgres://postgres:password@127.0.0.1:1/none")
        .expect("a lazy pool")
}

#[tokio::test]
async fn each_record_emits_one_audit_event_with_ids_only() {
    let canaries = Canaries::new(7);
    let audit = PgAudit::new(unreachable_pool());
    let (agent, jti) = (
        macro_uuid::generate_uuid_v7(),
        macro_uuid::generate_uuid_v7(),
    );
    let connection = format!("conn_{}", macro_uuid::generate_uuid_v7());
    audit
        .record(entry(&connection, Some(agent), Some(jti)))
        .await;

    let lines = events(&canaries, &connection);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    for field in [
        "provider=linear".to_owned(),
        "action=call".to_owned(),
        "status=200".to_owned(),
        "outcome=ok".to_owned(),
        format!("jti={jti}"),
        format!("agent_id={agent}"),
    ] {
        assert!(line.contains(&field), "no {field} in {line}");
    }
    assert!(
        !line.contains("routine_id"),
        "an absent ID is left out: {line}"
    );
    assert!(
        !line.contains("@example.com"),
        "the user is in the event: {line}"
    );
    assert!(
        !line.contains("secret-path"),
        "the path is in the event: {line}"
    );
    assert!(canaries.found_in(line).is_empty(), "{line}");
}

#[test]
fn the_outcome_is_the_status_class() {
    assert_eq!(outcome(204), "ok");
    assert_eq!(outcome(302), "ok");
    assert_eq!(outcome(404), "client_error");
    assert_eq!(outcome(503), "server_error");
}
