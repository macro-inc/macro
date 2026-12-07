use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;

const OWNER: &str = "macro|gemini-replay@example.com";
const MODEL: &str = "google/gemini-4-hydrogen";
const DAY_SECONDS: f64 = 86_400.0;

fn owner(id: &'static str) -> Owner {
    Owner::User(MacroUserIdStr::parse_from_str(id).unwrap())
}

/// A session row for the replay row's foreign key, with the user and bot
/// rows it needs in turn.
async fn seed_session(pool: &PgPool) -> AgentSessionId {
    let email = OWNER.strip_prefix("macro|").unwrap();
    let macro_user_id = sqlx::query_scalar!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (username) DO UPDATE SET username = EXCLUDED.username
        RETURNING id
        "#,
        uuid::Uuid::now_v7(),
        email,
        email,
        format!("stripe_{email}"),
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3) ON CONFLICT (id) DO NOTHING"#,
        OWNER,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    let bot_id = uuid::Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO bots (id, kind, name, handle, has_agent, owner_user_id) VALUES ($1, 'owned', 'Replay Bot', $2, true, $3)"#,
        bot_id,
        format!("replay-bot-{}", bot_id.simple()),
        OWNER,
    )
    .execute(pool)
    .await
    .unwrap();
    let session = AgentSessionId::new();
    sqlx::query!(
        r#"
        INSERT INTO agent_session (id, owner_id, bot_id, model, harness, repo_url, workspace, name)
        VALUES ($1, $2, $3, 'auto', 'macrod', 'https://github.com/example/example', '/workspace', 'Replay')
        "#,
        session.as_uuid(),
        OWNER,
        bot_id,
    )
    .execute(pool)
    .await
    .unwrap();
    session
}

/// Replay state whose serialized size is a little over `bytes`.
fn replay(bytes: usize) -> GeminiReplay {
    serde_json::from_value(serde_json::json!({
        "model": MODEL,
        "responses": [{
            "digest": vec![0; 32],
            "parts": [{"Text": {"bytes": 1, "signature": "s".repeat(bytes)}}]
        }]
    }))
    .unwrap()
}

fn request(id: i64) -> RequestId {
    RequestId::Number(id)
}

/// Backdate a row's save time by `seconds`.
async fn age(pool: &PgPool, session: AgentSessionId, request: &RequestId, seconds: f64) {
    sqlx::query!(
        "UPDATE agent_session_gemini_4_replay SET created_at = now() - make_interval(secs => $3)
         WHERE agent_session_id = $1 AND request_id = $2",
        session.as_uuid(),
        serde_json::to_string(request).unwrap(),
        seconds,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM agent_session_gemini_4_replay"#)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn state_loads_only_for_its_owner_and_a_retry_replaces_it(pool: PgPool) {
    let session = seed_session(&pool).await;
    let store = PgGeminiReplayStore(pool.clone());
    store
        .save(session, &owner(OWNER), &request(1), &replay(10))
        .await
        .unwrap();
    store
        .save(session, &owner(OWNER), &request(1), &replay(20))
        .await
        .unwrap();
    let loaded = store
        .load(session, &owner(OWNER), &[request(1), request(2)])
        .await
        .unwrap();
    assert_eq!(loaded.len(), 1);
    assert!(loaded[&request(1)] == replay(20));
    let stranger = owner("macro|someone-else@example.com");
    assert!(
        store
            .load(session, &stranger, &[request(1)])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .save(session, &stranger, &request(2), &replay(10))
            .await
            .is_err()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn expired_state_is_not_loaded_and_the_next_save_prunes_it(pool: PgPool) {
    let session = seed_session(&pool).await;
    let store = PgGeminiReplayStore(pool.clone());
    for id in 1..=3 {
        store
            .save(session, &owner(OWNER), &request(id), &replay(10))
            .await
            .unwrap();
    }
    let retention = f64::from(RETENTION_DAYS) * DAY_SECONDS;
    age(&pool, session, &request(1), retention + DAY_SECONDS).await;
    age(&pool, session, &request(2), retention - DAY_SECONDS).await;
    let loaded = store
        .load(
            session,
            &owner(OWNER),
            &[request(1), request(2), request(3)],
        )
        .await
        .unwrap();
    assert!(!loaded.contains_key(&request(1)));
    assert_eq!(loaded.len(), 2);

    store
        .save(session, &owner(OWNER), &request(4), &replay(10))
        .await
        .unwrap();
    assert_eq!(rows(&pool).await, 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_session_keeps_only_its_newest_state_within_the_budget(pool: PgPool) {
    let session = seed_session(&pool).await;
    let store = PgGeminiReplayStore(pool.clone());
    // Nine rows fit the session budget; a tenth pushes out the oldest.
    let turn = 900_000;
    for id in 1..=10 {
        store
            .save(session, &owner(OWNER), &request(id), &replay(turn))
            .await
            .unwrap();
        // Distinct save times, oldest first.
        age(
            &pool,
            session,
            &request(id),
            f64::from(20 - u8::try_from(id).unwrap()),
        )
        .await;
    }
    assert_eq!(rows(&pool).await, 9);
    let loaded = store
        .load(
            session,
            &owner(OWNER),
            &(1..=10).map(request).collect::<Vec<_>>(),
        )
        .await
        .unwrap();
    assert_eq!(loaded.len(), 9);
    assert!(!loaded.contains_key(&request(1)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_saves_share_the_expiry_backlog_without_failing(pool: PgPool) {
    let session = seed_session(&pool).await;
    let store = PgGeminiReplayStore(pool.clone());
    let retention = f64::from(RETENTION_DAYS) * DAY_SECONDS;
    // More expired rows than one save prunes.
    let expired = PRUNE_BATCH + 10;
    for id in 1..=expired {
        store
            .save(session, &owner(OWNER), &request(id), &replay(10))
            .await
            .unwrap();
    }
    for id in 1..=expired {
        age(&pool, session, &request(id), retention + DAY_SECONDS).await;
    }
    let saves = (0..8).map(|offset| {
        let store = PgGeminiReplayStore(pool.clone());
        async move {
            store
                .save(
                    session,
                    &owner(OWNER),
                    &request(1_000 + offset),
                    &replay(10),
                )
                .await
        }
    });
    for result in futures::future::join_all(saves).await {
        result.unwrap();
    }
    // Every fresh row survives; the expired backlog is gone, split between
    // the saves that skipped each other's locked rows.
    assert_eq!(rows(&pool).await, 8);
}
