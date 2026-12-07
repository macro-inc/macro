use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const OWNER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn row(owner: &str, connection_id: &str, app_slug: &str) -> ConnectorConnectionRow {
    ConnectorConnectionRow {
        connection_id: connection_id.to_owned(),
        user: user(owner),
        provider_id: app_slug.to_owned(),
        app_slug: app_slug.to_owned(),
        account_label: format!("{connection_id}@example.com"),
        status: ConnectionStatus::Active,
        enabled: true,
        name: format!("{app_slug} name"),
        connected_at: day(1),
    }
}

async fn add_other_user(pool: &PgPool) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ('019a0000-0000-7000-8000-000000000012', 'connector-other', 'other@example.com', 'connector-other')"
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'other@example.com', '019a0000-0000-7000-8000-000000000012')"#,
        OTHER,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A time on `day` of December 2026, as the table stores it (whole seconds).
fn day(day: u32) -> DateTime<Utc> {
    chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 12, day, 9, 0, 0).unwrap()
}

fn ids(rows: &[ConnectorConnectionRow]) -> Vec<&str> {
    rows.iter().map(|row| row.connection_id.as_str()).collect()
}

/// A user may hold several accounts of one app; each is its own row, and
/// listing shows only the caller's rows.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn several_accounts_per_app_listed_per_user(pool: PgPool) {
    add_other_user(&pool).await;
    let repo = ConnectorConnectionsRepo::new(pool);
    for stored in [
        row(OWNER, "conn_b", "linear"),
        row(OWNER, "conn_a", "linear"),
        row(OWNER, "conn_c", "notion"),
        row(OTHER, "conn_d", "linear"),
    ] {
        assert!(
            repo.upsert(&stored, OnExisting::TurnOn)
                .await
                .unwrap()
                .is_some()
        );
    }

    let listed = repo.list(&user(OWNER)).await.unwrap();
    assert_eq!(ids(&listed), ["conn_a", "conn_b", "conn_c"]);
    assert_eq!(listed[0], row(OWNER, "conn_a", "linear"));
    assert_eq!(ids(&repo.list(&user(OTHER)).await.unwrap()), ["conn_d"]);
}

/// Storing a connection again keeps the user's name, takes the service's
/// label and status, and turns it on only when asked.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn upsert_keeps_name_and_toggles_as_asked(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OWNER, "conn", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.rename(&user(OWNER), &["linear"], "Work Linear")
        .await
        .unwrap();
    repo.set_enabled(&user(OWNER), &["linear"], false)
        .await
        .unwrap();

    let mut again = row(OWNER, "conn", "linear");
    again.account_label = "new@example.com".to_owned();
    again.status = ConnectionStatus::NeedsReauth;
    again.connected_at = day(2);
    let kept = repo
        .upsert(&again, OnExisting::KeepToggle)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.name, "Work Linear");
    assert_eq!(kept.account_label, "new@example.com");
    assert_eq!(kept.status, ConnectionStatus::NeedsReauth);
    assert!(!kept.enabled);
    // Only the user connecting it again moves when it was connected.
    assert_eq!(kept.connected_at, day(1));

    let on = repo
        .upsert(&again, OnExisting::TurnOn)
        .await
        .unwrap()
        .unwrap();
    assert!(on.enabled);
    assert_eq!(on.name, "Work Linear");
    assert_eq!(on.connected_at, day(2));
    assert_eq!(
        repo.list(&user(OWNER)).await.unwrap()[0].connected_at,
        day(2)
    );
}

/// A connection id another user holds is never taken over or changed.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn another_users_connection_is_untouched(pool: PgPool) {
    add_other_user(&pool).await;
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OTHER, "conn", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();

    assert_eq!(
        repo.upsert(&row(OWNER, "conn", "notion"), OnExisting::TurnOn)
            .await
            .unwrap(),
        None
    );
    assert!(!repo.delete(&user(OWNER), "conn").await.unwrap());
    assert_eq!(
        repo.apply_event(
            "event_status",
            1,
            &EventChange::StatusChanged {
                user: user(OWNER),
                connection_id: "conn".to_owned(),
                status: ConnectionStatus::NeedsReauth,
            },
        )
        .await
        .unwrap(),
        Applied::Untouched
    );

    assert_eq!(
        repo.list(&user(OTHER)).await.unwrap(),
        [row(OTHER, "conn", "linear")]
    );
    assert!(repo.list(&user(OWNER)).await.unwrap().is_empty());
}

/// Holders are the users with an enabled row under any of the slugs.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn holders_are_enabled_rows_under_the_slugs(pool: PgPool) {
    add_other_user(&pool).await;
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OWNER, "conn_a", "slack_v2"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.upsert(&row(OWNER, "conn_b", "slack"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.upsert(&row(OTHER, "conn_c", "slack"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.set_enabled(&user(OTHER), &["slack"], false)
        .await
        .unwrap();

    assert_eq!(
        repo.holders(&["slack", "slack_v2"]).await.unwrap(),
        [user(OWNER)]
    );
    assert!(repo.holders(&["notion"]).await.unwrap().is_empty());
}

/// Deleting removes only that connection.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn delete_removes_one_connection(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OWNER, "conn_a", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.upsert(&row(OWNER, "conn_b", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();

    assert!(repo.delete(&user(OWNER), "conn_a").await.unwrap());
    assert!(!repo.delete(&user(OWNER), "conn_a").await.unwrap());
    assert_eq!(ids(&repo.list(&user(OWNER)).await.unwrap()), ["conn_b"]);
}

/// Each event applies once: a repeated delivery of the same id changes
/// nothing, even after the row it made was changed since.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn events_apply_once_per_id(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    let connected = EventChange::Connected(row(OWNER, "conn", "linear"));

    assert_eq!(
        repo.apply_event("event_1", 2, &connected).await.unwrap(),
        Applied::Inserted(row(OWNER, "conn", "linear"))
    );
    assert_eq!(
        repo.apply_event("event_1", 2, &connected).await.unwrap(),
        Applied::Repeated
    );

    let disconnected = EventChange::Disconnected {
        user: user(OWNER),
        connection_id: "conn".to_owned(),
    };
    assert_eq!(
        repo.apply_event("event_2", 4, &disconnected).await.unwrap(),
        Applied::Removed {
            row: row(OWNER, "conn", "linear"),
            app_remains: false,
        }
    );
    // The first event delivered again must not bring the connection back.
    assert_eq!(
        repo.apply_event("event_1", 2, &connected).await.unwrap(),
        Applied::Repeated
    );
    assert!(repo.list(&user(OWNER)).await.unwrap().is_empty());
}

/// A status change sets the status and nothing else; a `Connected` event
/// for a connection the user turned off keeps it off.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn status_events_and_reconnect_events_keep_the_toggle(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OWNER, "conn", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();
    repo.set_enabled(&user(OWNER), &["linear"], false)
        .await
        .unwrap();

    let Applied::Updated(changed) = repo
        .apply_event(
            "event_status",
            6,
            &EventChange::StatusChanged {
                user: user(OWNER),
                connection_id: "conn".to_owned(),
                status: ConnectionStatus::NeedsReauth,
            },
        )
        .await
        .unwrap()
    else {
        panic!("the status change named the stored row");
    };
    assert_eq!(changed.status, ConnectionStatus::NeedsReauth);
    assert!(!changed.enabled);

    let Applied::Updated(reconnected) = repo
        .apply_event(
            "event_connected",
            7,
            &EventChange::Connected(row(OWNER, "conn", "linear")),
        )
        .await
        .unwrap()
    else {
        panic!("the connected event stored the row");
    };
    assert_eq!(reconnected.status, ConnectionStatus::Active);
    assert!(!reconnected.enabled);
}

/// Applied event ids older than a week are pruned as later events apply.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn old_event_ids_are_pruned(pool: PgPool) {
    sqlx::query!(
        "INSERT INTO connector_events_applied (event_id, applied_at) VALUES ('old', NOW() - INTERVAL '8 days'), ('recent', NOW() - INTERVAL '6 days')"
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = ConnectorConnectionsRepo::new(pool.clone());
    repo.apply_event(
        "new",
        8,
        &EventChange::Disconnected {
            user: user(OWNER),
            connection_id: "missing".to_owned(),
        },
    )
    .await
    .unwrap();

    let kept =
        sqlx::query_scalar!("SELECT event_id FROM connector_events_applied ORDER BY event_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(kept, ["new", "recent"]);
}

/// A `Connected` event inserts a connection nobody stored, and only updates
/// one the confirmed flow stored first; a `Disconnected` event says, from
/// the same transaction, whether another connection to the app remains.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn events_say_whether_they_inserted_and_what_remains(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    repo.upsert(&row(OWNER, "conn_a", "slack"), OnExisting::TurnOn)
        .await
        .unwrap();

    assert!(matches!(
        repo.apply_event(
            "event_1",
            9,
            &EventChange::Connected(row(OWNER, "conn_a", "slack"))
        )
        .await
        .unwrap(),
        Applied::Updated(_)
    ));
    assert!(matches!(
        repo.apply_event(
            "event_2",
            10,
            &EventChange::Connected(row(OWNER, "conn_b", "slack_v2"))
        )
        .await
        .unwrap(),
        Applied::Inserted(_)
    ));

    let disconnect = |id: &str| EventChange::Disconnected {
        user: user(OWNER),
        connection_id: id.to_owned(),
    };
    assert!(matches!(
        repo.apply_event("event_3", 11, &disconnect("conn_a"))
            .await
            .unwrap(),
        Applied::Removed {
            app_remains: true,
            ..
        }
    ));
    assert!(matches!(
        repo.apply_event("event_4", 12, &disconnect("conn_b"))
            .await
            .unwrap(),
        Applied::Removed {
            app_remains: false,
            ..
        }
    ));
}

/// An event older than one already applied to its connection changes
/// nothing, whatever its id: a status change delivered after a later one,
/// and a `Connected` delivered after the connection's `Disconnected`.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn an_event_older_than_its_connections_last_changes_nothing(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool);
    let connected = EventChange::Connected(row(OWNER, "conn", "linear"));
    let status = |status| EventChange::StatusChanged {
        user: user(OWNER),
        connection_id: "conn".to_owned(),
        status,
    };

    assert!(matches!(
        repo.apply_event("event_connected", 10, &connected)
            .await
            .unwrap(),
        Applied::Inserted(_)
    ));
    assert!(matches!(
        repo.apply_event("event_newer", 30, &status(ConnectionStatus::NeedsReauth))
            .await
            .unwrap(),
        Applied::Updated(_)
    ));
    assert_eq!(
        repo.apply_event("event_older", 20, &status(ConnectionStatus::Active))
            .await
            .unwrap(),
        Applied::Superseded
    );
    assert_eq!(
        repo.list(&user(OWNER)).await.unwrap()[0].status,
        ConnectionStatus::NeedsReauth
    );

    assert!(matches!(
        repo.apply_event(
            "event_disconnected",
            40,
            &EventChange::Disconnected {
                user: user(OWNER),
                connection_id: "conn".to_owned(),
            },
        )
        .await
        .unwrap(),
        Applied::Removed { .. }
    ));
    // The service's Connected (sequence 10) again, under a new id.
    assert_eq!(
        repo.apply_event("event_connected_again", 10, &connected)
            .await
            .unwrap(),
        Applied::Superseded
    );
    assert!(repo.list(&user(OWNER)).await.unwrap().is_empty());
}

/// The sequences of connections that are gone are pruned after a week;
/// a live connection's is kept however old.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn old_sequences_of_gone_connections_are_pruned(pool: PgPool) {
    let repo = ConnectorConnectionsRepo::new(pool.clone());
    repo.upsert(&row(OWNER, "live", "linear"), OnExisting::TurnOn)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO connector_event_sequences (connection_id, last_sequence, applied_at) VALUES ('live', 1, NOW() - INTERVAL '30 days'), ('gone', 2, NOW() - INTERVAL '8 days'), ('recent', 3, NOW() - INTERVAL '6 days')"
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.apply_event(
        "new",
        4,
        &EventChange::Disconnected {
            user: user(OWNER),
            connection_id: "missing".to_owned(),
        },
    )
    .await
    .unwrap();

    let kept = sqlx::query_scalar!(
        "SELECT connection_id FROM connector_event_sequences ORDER BY connection_id"
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, ["live", "missing", "recent"]);
}
