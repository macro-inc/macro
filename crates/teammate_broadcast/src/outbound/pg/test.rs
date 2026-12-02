use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;

const TEAM_A: &str = "00000000-0000-7000-8000-0000000000aa";
const TEAM_B: &str = "00000000-0000-7000-8000-0000000000bb";
const SAM: &str = "macro|sam@agents.macro.invalid";
const KIM: &str = "macro|kim@agents.macro.invalid";
const LEE: &str = "macro|lee@agents.macro.invalid";

/// Three teammates: Sam on team A and the `dev` channel at 3.1.0, Kim on
/// team A with no channel (the default, `stable`), Lee on team B on `dev`.
async fn seed(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('01900000-0000-7000-8000-00000000000c', 'sam', 'sam@agents.macro.invalid', 'cus_sam'),
            ('01900000-0000-7000-8000-00000000000d', 'kim', 'kim@agents.macro.invalid', 'cus_kim'),
            ('01900000-0000-7000-8000-00000000000e', 'lee', 'lee@agents.macro.invalid', 'cus_lee');
        INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES
            ('macro|sam@agents.macro.invalid', 'sam@agents.macro.invalid', '01900000-0000-7000-8000-00000000000c', TRUE),
            ('macro|kim@agents.macro.invalid', 'kim@agents.macro.invalid', '01900000-0000-7000-8000-00000000000d', TRUE),
            ('macro|lee@agents.macro.invalid', 'lee@agents.macro.invalid', '01900000-0000-7000-8000-00000000000e', TRUE);
        INSERT INTO release_channel (channel, major, is_default) VALUES ('stable', 3, TRUE), ('dev', 3, FALSE);
        INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units)
        VALUES ('00000000-0000-7000-8000-00000000b0b0', 'host', 9, 9);
        INSERT INTO hosted_runtime
            (id, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, agent_user_id, runtime_channel, runtime_version)
        VALUES
            ('00000000-0000-7000-8000-0000000000c1', '00000000-0000-7000-8000-0000000000aa',
                'Sam', 'standard', 4, 8, 100, 'standard@2026-11', '{}', 'macro|owner@example.com',
                'price_standard', 'buy-1', '00000000-0000-7000-8000-00000000b0b0',
                'macro|sam@agents.macro.invalid', 'dev', '3.1.0'),
            ('00000000-0000-7000-8000-0000000000c2', '00000000-0000-7000-8000-0000000000aa',
                'Kim', 'standard', 4, 8, 100, 'standard@2026-11', '{}', 'macro|owner@example.com',
                'price_standard', 'buy-2', '00000000-0000-7000-8000-00000000b0b0',
                'macro|kim@agents.macro.invalid', NULL, NULL),
            ('00000000-0000-7000-8000-0000000000c3', '00000000-0000-7000-8000-0000000000bb',
                'Lee', 'standard', 4, 8, 100, 'standard@2026-11', '{}', 'macro|owner@example.com',
                'price_standard', 'buy-3', '00000000-0000-7000-8000-00000000b0b0',
                'macro|lee@agents.macro.invalid', 'dev', '3.0.0');
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap()
}

fn message(id: &str, kind: BroadcastKind, targets: Targets) -> NewBroadcast {
    NewBroadcast {
        id: MessageId::try_from(id.to_owned()).unwrap(),
        kind,
        text: "Stop browsing; read the incident note.".to_owned(),
        targets,
        source: Source {
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            pr: Some(12),
            author: "ops".to_owned(),
        },
    }
}

async fn insert(repo: &PgBroadcastRepo, broadcast: &NewBroadcast) -> Option<Sent> {
    let sha = broadcast.content_sha256().unwrap();
    repo.insert(
        broadcast,
        Sending {
            id: Uuid::now_v7(),
            content_sha256: &sha,
            traceparent: None,
        },
    )
    .await
    .unwrap()
}

/// Sends a new message, under a fresh id.
async fn send(repo: &PgBroadcastRepo, kind: BroadcastKind, targets: Targets) -> Sent {
    let id = format!(
        "{:04}-test",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    insert(repo, &message(&id, kind, targets)).await.unwrap()
}

static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn filters_choose_teammates_by_team_channel_and_version(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool);

    let everyone = send(&repo, BroadcastKind::Notice, Targets::default()).await;
    assert_eq!(everyone.deliveries, 3);

    let team_a = send(
        &repo,
        BroadcastKind::Notice,
        Targets {
            teams: Some(vec![uuid(TEAM_A)]),
            ..Targets::default()
        },
    )
    .await;
    assert_eq!(team_a.deliveries, 2);

    // Kim has no channel of its own, so it follows the default, `stable`.
    let stable = send(
        &repo,
        BroadcastKind::Notice,
        Targets {
            channels: Some(vec!["stable".to_owned()]),
            ..Targets::default()
        },
    )
    .await;
    assert_eq!(stable.deliveries, 1);
    assert_eq!(
        repo.pending(KIM, Utc::now())
            .await
            .unwrap()
            .deliveries
            .len(),
        3
    );

    let dev_on_b = send(
        &repo,
        BroadcastKind::Notice,
        Targets {
            teams: Some(vec![uuid(TEAM_B)]),
            channels: Some(vec!["dev".to_owned()]),
            runtime_versions: Some(vec!["3.1.0".to_owned()]),
        },
    )
    .await;
    assert_eq!(dev_on_b.deliveries, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pending_is_ordered_delivered_once_and_acked_only_after_delivery(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool);
    let first = send(&repo, BroadcastKind::Notice, Targets::default()).await;
    let second = send(&repo, BroadcastKind::Stop, Targets::default()).await;

    // An id never pulled can't be acknowledged.
    assert_eq!(
        repo.ack(SAM, &[first.broadcast.id], Utc::now())
            .await
            .unwrap(),
        0
    );

    let pulled = repo.pending(SAM, Utc::now()).await.unwrap().deliveries;
    assert_eq!(
        pulled
            .iter()
            .map(|delivery| delivery.id)
            .collect::<Vec<_>>(),
        vec![first.broadcast.id, second.broadcast.id]
    );
    assert!(pulled[0].seq < pulled[1].seq);

    // Until acknowledged, a delivery comes back.
    assert_eq!(
        repo.pending(SAM, Utc::now())
            .await
            .unwrap()
            .deliveries
            .len(),
        2
    );
    assert_eq!(
        repo.ack(SAM, &[first.broadcast.id], Utc::now())
            .await
            .unwrap(),
        1
    );
    // Acknowledging twice changes nothing; another agent's ack touches only its own.
    assert_eq!(
        repo.ack(SAM, &[first.broadcast.id], Utc::now())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        repo.pending(SAM, Utc::now())
            .await
            .unwrap()
            .deliveries
            .iter()
            .map(|delivery| delivery.id)
            .collect::<Vec<_>>(),
        vec![second.broadcast.id]
    );

    let report = repo.report(second.broadcast.id).await.unwrap().unwrap();
    assert_eq!((report.matched, report.delivered, report.acked), (3, 1, 0));
    assert_eq!(report.broadcast.content_sha256.len(), 64);
    assert!(
        report
            .receipts
            .iter()
            .all(|receipt| !receipt.agent.contains('@'))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stop_stands_until_a_newer_matching_resume(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool.clone());
    assert_eq!(repo.standing_stop(SAM).await.unwrap(), None);

    let stop = send(&repo, BroadcastKind::Stop, Targets::default()).await;
    for agent in [SAM, KIM, LEE] {
        assert_eq!(
            repo.standing_stop(agent).await.unwrap(),
            Some(stop.broadcast.id)
        );
    }

    // A resume for team A lifts the stop there only.
    send(
        &repo,
        BroadcastKind::Resume,
        Targets {
            teams: Some(vec![uuid(TEAM_A)]),
            ..Targets::default()
        },
    )
    .await;
    assert_eq!(repo.standing_stop(SAM).await.unwrap(), None);
    assert_eq!(repo.standing_stop(KIM).await.unwrap(), None);
    assert_eq!(
        repo.standing_stop(LEE).await.unwrap(),
        Some(stop.broadcast.id)
    );

    // A notice never changes whether a teammate is stopped.
    send(&repo, BroadcastKind::Notice, Targets::default()).await;
    assert_eq!(
        repo.standing_stop(LEE).await.unwrap(),
        Some(stop.broadcast.id)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_created_during_a_stop_is_stopped_and_told(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool.clone());
    let stop = send(&repo, BroadcastKind::Stop, Targets::default()).await;
    let notice = send(&repo, BroadcastKind::Notice, Targets::default()).await;

    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('01900000-0000-7000-8000-00000000000f', 'new', 'new@agents.macro.invalid', 'cus_new');
        INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES
            ('macro|new@agents.macro.invalid', 'new@agents.macro.invalid', '01900000-0000-7000-8000-00000000000f', TRUE);
        INSERT INTO hosted_runtime
            (id, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, agent_user_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000c4', '00000000-0000-7000-8000-0000000000bb',
                'New', 'standard', 4, 8, 100, 'standard@2026-11', '{}', 'macro|owner@example.com',
                'price_standard', 'buy-4', '00000000-0000-7000-8000-00000000b0b0',
                'macro|new@agents.macro.invalid');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let new = "macro|new@agents.macro.invalid";
    // Its pull says it is stopped, whatever it has seen.
    assert_eq!(
        repo.pending(new, Utc::now()).await.unwrap().standing,
        Some(Standing {
            kind: BroadcastKind::Stop,
            seq: stop.broadcast.seq,
        })
    );
    assert_eq!(
        repo.standing_stop(new).await.unwrap(),
        Some(stop.broadcast.id)
    );
    // It learns of the stop that holds it, but not of the notice: a notice
    // reaches the teammates it matched when it was sent.
    let pulled = repo.pending(new, Utc::now()).await.unwrap().deliveries;
    assert_eq!(
        pulled
            .iter()
            .map(|delivery| delivery.id)
            .collect::<Vec<_>>(),
        vec![stop.broadcast.id]
    );
    assert_ne!(pulled[0].id, notice.broadcast.id);
    // And once acknowledged, it is not delivered again.
    repo.ack(new, &[stop.broadcast.id], Utc::now())
        .await
        .unwrap();
    assert!(
        repo.pending(new, Utc::now())
            .await
            .unwrap()
            .deliveries
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_that_stops_matching_a_stop_is_no_longer_stopped(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool.clone());
    let stop = send(
        &repo,
        BroadcastKind::Stop,
        Targets {
            runtime_versions: Some(vec!["3.1.0".to_owned()]),
            ..Targets::default()
        },
    )
    .await;
    assert_eq!(stop.deliveries, 1);
    assert_eq!(
        repo.standing_stop(SAM).await.unwrap(),
        Some(stop.broadcast.id)
    );

    // Updated past the version the stop names, it is no longer stopped,
    // though no resume was sent.
    sqlx::query!(
        "UPDATE hosted_runtime SET runtime_version = '3.2.0' WHERE agent_user_id = $1",
        SAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.standing_stop(SAM).await.unwrap(), None);
    assert_eq!(repo.pending(SAM, Utc::now()).await.unwrap().standing, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn received_pages_one_teammates_broadcasts_newest_first(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool.clone());
    let first = send(&repo, BroadcastKind::Notice, Targets::default()).await;
    let second = send(&repo, BroadcastKind::Stop, Targets::default()).await;
    let third = send(&repo, BroadcastKind::Resume, Targets::default()).await;
    let since = first.broadcast.sent_at;

    sqlx::raw_sql(
        r#"
        INSERT INTO team (id, name, owner_id) VALUES
            ('00000000-0000-7000-8000-0000000000aa', 'A', 'macro|sam@agents.macro.invalid');
        INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES
            ('macro|sam@agents.macro.invalid', '00000000-0000-7000-8000-0000000000aa', '{}');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    // Another team's teammate is not this team's to read.
    assert_eq!(
        repo.received(uuid(TEAM_B), SAM, since, None, 2)
            .await
            .unwrap(),
        None
    );

    let page = repo
        .received(uuid(TEAM_A), SAM, since, None, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        page.iter()
            .map(|entry| entry.broadcast_id)
            .collect::<Vec<_>>(),
        vec![third.broadcast.id, second.broadcast.id]
    );
    let next = repo
        .received(uuid(TEAM_A), SAM, since, Some(page[1].seq), 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        next.iter()
            .map(|entry| entry.broadcast_id)
            .collect::<Vec<_>>(),
        vec![first.broadcast.id]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_is_sent_once_and_its_id_never_says_something_else(pool: PgPool) {
    seed(&pool).await;
    let repo = PgBroadcastRepo::new(pool);
    let first = message("0001-incident", BroadcastKind::Notice, Targets::default());

    let sent = insert(&repo, &first).await.unwrap();
    assert!(!sent.replayed);
    assert_eq!(sent.deliveries, 3);
    assert_eq!(sent.broadcast.source.pr, Some(12));

    // CI sends it again: the same broadcast, nothing new delivered.
    let again = insert(&repo, &first).await.unwrap();
    assert!(again.replayed);
    assert_eq!(again.broadcast.id, sent.broadcast.id);
    assert_eq!(again.deliveries, 3);
    assert_eq!(
        repo.pending(SAM, Utc::now())
            .await
            .unwrap()
            .deliveries
            .len(),
        1
    );

    // The same id saying something else is refused.
    let changed = NewBroadcast {
        text: "Something else.".to_owned(),
        ..first
    };
    assert_eq!(insert(&repo, &changed).await, None);
}
