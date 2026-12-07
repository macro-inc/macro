use super::*;
use async_trait::async_trait;
use connector_core::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Error as ServiceError, MacroUserId, Provider,
    ProviderKind, Result as ServiceResult, SessionId, SessionOutcome,
};
use connector_core::ports::inbound::Connect;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

const OWNER: &str = "macro|owner@example.com";

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned()
}

/// A catalog listing Notion's MCP server.
struct Catalog;

#[async_trait]
impl Connect for Catalog {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        Ok(vec![Provider {
            id: ProviderId("notion-mcp".to_owned()),
            name: "Notion".to_owned(),
            kind: ProviderKind::Mcp,
            icon_url: None,
            scopes: Vec::new(),
        }])
    }

    async fn begin(
        &self,
        _user: &MacroUserId,
        _target: ConnectTarget,
        _opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        Err(ServiceError::Unavailable)
    }

    async fn session(&self, _user: &MacroUserId, _id: &SessionId) -> ServiceResult<SessionOutcome> {
        Err(ServiceError::Unavailable)
    }
}

fn events(pool: &PgPool) -> RepoServiceEvents {
    RepoServiceEvents::new(
        ConnectorConnectionsRepo::new(pool.clone()),
        Arc::new(ProviderCatalog::new(Arc::new(Catalog))),
    )
}

fn connected(connection_id: &str) -> ServiceEvent {
    ServiceEvent::Connected {
        user: owner(),
        connection_id: connection_id.to_owned(),
        provider_id: "notion-mcp".to_owned(),
        account_label: "owner@example.com".to_owned(),
        working: true,
    }
}

fn disconnected(connection_id: &str) -> ServiceEvent {
    ServiceEvent::Disconnected {
        user: owner(),
        connection_id: connection_id.to_owned(),
    }
}

fn notion() -> ConnectorKey {
    ConnectorKey::App(ConnectorId::parse("notion").unwrap())
}

async fn stored(pool: &PgPool) -> Vec<ConnectorConnectionRow> {
    ConnectorConnectionsRepo::new(pool.clone())
        .list(&owner())
        .await
        .unwrap()
}

/// `Connected` stores the connection under its app with the provider's
/// name; delivered twice, the second changes nothing and fires nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn connected_twice_applies_once(pool: PgPool) {
    let events = events(&pool);
    assert_eq!(
        events.apply("event_1", 1, connected("conn")).await.unwrap(),
        EventEffect::Connected {
            user: owner(),
            key: notion()
        }
    );
    assert_eq!(
        events.apply("event_1", 1, connected("conn")).await.unwrap(),
        EventEffect::Repeated
    );
    let rows = stored(&pool).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].app_slug, "notion");
    assert_eq!(rows[0].name, "Notion");
    assert_eq!(rows[0].status, ConnectionStatus::Active);
}

/// A status change sets the status quietly; `Disconnected` removes the
/// app only with its last connection, and once.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn status_and_disconnects(pool: PgPool) {
    let events = events(&pool);
    events
        .apply("event_a", 3, connected("conn_a"))
        .await
        .unwrap();
    events
        .apply("event_b", 4, connected("conn_b"))
        .await
        .unwrap();

    let status = ServiceEvent::StatusChanged {
        user: owner(),
        connection_id: "conn_a".to_owned(),
        working: false,
    };
    assert_eq!(
        events.apply("event_status", 5, status).await.unwrap(),
        EventEffect::Quiet
    );
    assert_eq!(stored(&pool).await[0].status, ConnectionStatus::NeedsReauth);

    assert_eq!(
        events
            .apply("event_gone_a", 6, disconnected("conn_a"))
            .await
            .unwrap(),
        EventEffect::Quiet
    );
    assert_eq!(
        events
            .apply("event_gone_b", 7, disconnected("conn_b"))
            .await
            .unwrap(),
        EventEffect::Removed {
            user: owner(),
            key: notion()
        }
    );
    assert_eq!(
        events
            .apply("event_gone_b", 7, disconnected("conn_b"))
            .await
            .unwrap(),
        EventEffect::Repeated
    );
    // A late copy of the first `Connected` doesn't bring it back.
    assert_eq!(
        events
            .apply("event_a", 3, connected("conn_a"))
            .await
            .unwrap(),
        EventEffect::Repeated
    );
    assert!(stored(&pool).await.is_empty());
}

/// An event about a provider that is no app is applied as nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn unknown_provider_is_quiet(pool: PgPool) {
    let event = ServiceEvent::Connected {
        user: owner(),
        connection_id: "conn".to_owned(),
        provider_id: "Not A Slug".to_owned(),
        account_label: "x".to_owned(),
        working: true,
    };
    assert_eq!(
        events(&pool).apply("event", 10, event).await.unwrap(),
        EventEffect::Quiet
    );
    assert!(stored(&pool).await.is_empty());
}

/// A connection the confirmed flow stored was announced then: its
/// `Connected` event updates it quietly, so the connected hooks fire once.
/// One first heard of in the event is announced.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn connected_announces_only_a_connection_the_flow_did_not_store(pool: PgPool) {
    use crate::connector_connections::OnExisting;

    let repo = ConnectorConnectionsRepo::new(pool.clone());
    repo.upsert(
        &ConnectorConnectionRow {
            connection_id: "conn_confirmed".to_owned(),
            user: owner(),
            provider_id: "notion-mcp".to_owned(),
            app_slug: "notion".to_owned(),
            account_label: "owner@example.com".to_owned(),
            status: ConnectionStatus::Active,
            enabled: true,
            name: "Notion".to_owned(),
            connected_at: chrono::Utc::now(),
        },
        OnExisting::TurnOn,
    )
    .await
    .unwrap();
    let events = events(&pool);

    assert_eq!(
        events
            .apply("event_confirmed", 11, connected("conn_confirmed"))
            .await
            .unwrap(),
        EventEffect::Quiet
    );
    assert_eq!(
        events
            .apply("event_fresh", 12, connected("conn_fresh"))
            .await
            .unwrap(),
        EventEffect::Connected {
            user: owner(),
            key: notion()
        }
    );
}

/// A `Connected` delivered after its connection's `Disconnected`, though
/// the service sent it first, is superseded: the connection stays gone.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_connected_older_than_the_disconnect_is_superseded(pool: PgPool) {
    let events = events(&pool);
    events
        .apply("event_connected", 1, connected("conn"))
        .await
        .unwrap();
    events
        .apply("event_gone", 2, disconnected("conn"))
        .await
        .unwrap();

    assert_eq!(
        events
            .apply("event_connected_late", 1, connected("conn"))
            .await
            .unwrap(),
        EventEffect::Superseded
    );
    assert!(stored(&pool).await.is_empty());
}
