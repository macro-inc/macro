use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::num::NonZeroU16;

/// An agent teammate's account: a user with a `team_agents` row.
async fn teammate_account(pool: &PgPool, name: &str) -> MacroUserIdStr<'static> {
    let email = format!("{name}@agents.example.com");
    let user = MacroUserIdStr::try_from_email(&email).unwrap();
    let macro_user = macro_uuid::generate_uuid_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(macro_user)
    .bind(name)
    .bind(&email)
    .bind(format!("cus_{name}"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES ($1, $2, $3, TRUE)"#,
    )
    .bind(user.as_ref())
    .bind(&email)
    .bind(macro_user)
    .execute(pool)
    .await
    .unwrap();
    let team = macro_uuid::generate_uuid_v7();
    sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', $2)")
        .bind(team)
        .bind(user.as_ref())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')")
        .bind(user.as_ref())
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    user
}

fn person() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("person@example.com").unwrap()
}

fn slots(pool: &PgPool, max_live: u16) -> PgFanoutSlots {
    PgFanoutSlots::new(
        pool.clone(),
        MaxLiveFanout::new(NonZeroU16::new(max_live).unwrap()),
    )
}

async fn session(pool: &PgPool) -> AgentSessionId {
    let id = macro_uuid::generate_uuid_v7();
    let owner = person();
    sqlx::query!(
        r#"
        INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming)
        VALUES ($1, $2, $3, 'fixed', 'macrod', '/workspace', false)
        "#,
        id,
        owner.as_ref(),
        bot_id::MACRO_NEW_BOT_ID.as_uuid(),
    )
    .execute(pool)
    .await
    .unwrap();
    AgentSessionId::new_from_uuid(id)
}

/// The session's turn ended a while ago: past the claim grace, and idle.
async fn finished(pool: &PgPool, session: AgentSessionId) {
    sqlx::query!(
        "UPDATE agent_session SET turn_state = 'idle' WHERE id = $1",
        session.as_uuid()
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        UPDATE agent_session_fanout_slot SET claimed_at = now() - interval '10 minutes'
        WHERE session_id = $1
        "#,
        session.as_uuid()
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_runs_up_to_the_cap_and_the_rest_wait_in_order(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 2);
    let [first, second, third, fourth] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];

    assert_eq!(
        slots.claim(&teammate, first).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, second).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, third).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.claim(&teammate, fourth).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );
    // Asking again keeps a session's place.
    assert_eq!(
        slots.claim(&teammate, third).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    // Both slots are held, so the sweep has nobody to wake yet.
    assert!(slots.wakeable(&teammate).await.unwrap().is_empty());
    assert_eq!(
        slots.waiting_teammates(10).await.unwrap(),
        vec![teammate.clone()]
    );

    // A finished turn frees its slot for the oldest waiting session, and a
    // later one still waits.
    finished(&pool, first).await;
    assert_eq!(slots.wakeable(&teammate).await.unwrap(), vec![third]);
    assert_eq!(
        slots.claim(&teammate, fourth).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );
    assert_eq!(
        slots.claim(&teammate, third).await.unwrap(),
        SlotClaim::Running
    );
    assert!(slots.wakeable(&teammate).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_turn_still_running_holds_its_slot_past_the_grace(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let running = session(&pool).await;
    let next = session(&pool).await;
    assert_eq!(
        slots.claim(&teammate, running).await.unwrap(),
        SlotClaim::Running
    );
    finished(&pool, running).await;
    sqlx::query!(
        "UPDATE agent_session SET turn_state = 'running' WHERE id = $1",
        running.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        slots.claim(&teammate, next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_session_lets_the_next_one_go_first(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let [running, gone, next] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];
    assert_eq!(
        slots.claim(&teammate, running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, gone).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.claim(&teammate, next).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );

    // One waiter gives up its place, and the running one finishes: its
    // slot is free at once, without waiting out the grace.
    slots.release(gone).await.unwrap();
    slots.release(running).await.unwrap();

    assert_eq!(
        slots.claim(&teammate, next).await.unwrap(),
        SlotClaim::Running
    );
    assert!(slots.waiting_teammates(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn teammates_have_separate_caps(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let mine = session(&pool).await;
    let theirs = session(&pool).await;
    let someone_else = teammate_account(&pool, "grace").await;

    assert_eq!(
        slots.claim(&teammate, mine).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&someone_else, theirs).await.unwrap(),
        SlotClaim::Running
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_archived_waiter_holds_no_place_in_line(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let [running, archived, next] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];
    assert_eq!(
        slots.claim(&teammate, running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, archived).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    sqlx::query!(
        "UPDATE agent_session SET archived_by = 'user', archived_at = now() WHERE id = $1",
        archived.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        slots.claim(&teammate, next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    slots.release(running).await.unwrap();
    assert_eq!(slots.wakeable(&teammate).await.unwrap(), vec![next]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_whose_only_waiter_is_archived_is_not_swept(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let [running, archived] = [session(&pool).await, session(&pool).await];
    assert_eq!(
        slots.claim(&teammate, running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, archived).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    sqlx::query!(
        "UPDATE agent_session SET archived_by = 'user', archived_at = now() WHERE id = $1",
        archived.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(slots.waiting_teammates(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_slot_claimed_for_a_starting_sandbox_holds_before_its_turn_shows(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let starting = session(&pool).await;
    let next = session(&pool).await;
    assert_eq!(
        slots.claim(&teammate, starting).await.unwrap(),
        SlotClaim::Running
    );
    // A minute into a cold start, the session still shows no turn.
    sqlx::query!(
        r#"
        UPDATE agent_session_fanout_slot SET claimed_at = now() - interval '1 minute'
        WHERE session_id = $1
        "#,
        starting.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        slots.claim(&teammate, next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_slot_given_back_frees_it_and_its_session_is_retried_later_at_the_back(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);
    let [running, first] = [session(&pool).await, session(&pool).await];
    assert_eq!(
        slots.claim(&teammate, running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&teammate, first).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );

    // The running one could not start its turn: its slot is free, and it
    // waits behind the others; a waiter's wake that failed before it
    // claimed gives back nothing.
    slots.give_back(running).await.unwrap();
    slots.give_back(first).await.unwrap();
    assert_eq!(slots.wakeable(&teammate).await.unwrap(), vec![first]);
    assert_eq!(
        slots.claim(&teammate, first).await.unwrap(),
        SlotClaim::Running
    );

    // Once its retry is due, it is woken again when a slot frees.
    sqlx::query(
        "UPDATE agent_session_fanout_slot SET waiting_since = now() - interval '1 second' WHERE session_id = $1",
    )
    .bind(running.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    slots.release(first).await.unwrap();
    assert_eq!(slots.wakeable(&teammate).await.unwrap(), vec![running]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_teammate_s_account_is_a_teammate(pool: PgPool) {
    let teammate = teammate_account(&pool, "ada").await;
    let slots = slots(&pool, 1);

    assert!(slots.is_teammate(&teammate).await.unwrap());
    assert!(!slots.is_teammate(&person()).await.unwrap());
}
