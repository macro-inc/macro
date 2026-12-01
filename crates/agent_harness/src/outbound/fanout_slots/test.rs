use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::num::NonZeroU16;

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
async fn a_person_runs_up_to_the_cap_and_the_rest_wait_in_order(pool: PgPool) {
    let slots = slots(&pool, 2);
    let [first, second, third, fourth] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];

    assert_eq!(
        slots.claim(&person(), first).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), second).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), third).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.claim(&person(), fourth).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );
    // Asking again keeps a session's place.
    assert_eq!(
        slots.claim(&person(), third).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.waiting(&person(), 10).await.unwrap(),
        vec![third, fourth]
    );
    assert_eq!(slots.waiting_users(10).await.unwrap(), vec![person()]);

    // A finished turn frees its slot for the oldest waiting session, and a
    // later one still waits.
    finished(&pool, first).await;
    assert_eq!(
        slots.claim(&person(), fourth).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );
    assert_eq!(
        slots.claim(&person(), third).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(slots.waiting(&person(), 10).await.unwrap(), vec![fourth]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_turn_still_running_holds_its_slot_past_the_grace(pool: PgPool) {
    let slots = slots(&pool, 1);
    let running = session(&pool).await;
    let next = session(&pool).await;
    assert_eq!(
        slots.claim(&person(), running).await.unwrap(),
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
        slots.claim(&person(), next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_session_lets_the_next_one_go_first(pool: PgPool) {
    let slots = slots(&pool, 1);
    let [running, gone, next] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];
    assert_eq!(
        slots.claim(&person(), running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), gone).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.claim(&person(), next).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );

    // One waiter gives up its place, and the running one finishes: its
    // slot is free at once, without waiting out the grace.
    slots.release(gone).await.unwrap();
    slots.release(running).await.unwrap();

    assert_eq!(
        slots.claim(&person(), next).await.unwrap(),
        SlotClaim::Running
    );
    assert!(slots.waiting_users(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_have_separate_caps(pool: PgPool) {
    let slots = slots(&pool, 1);
    let mine = session(&pool).await;
    let theirs = session(&pool).await;
    let someone_else = MacroUserIdStr::try_from_email("other@example.com").unwrap();

    assert_eq!(
        slots.claim(&person(), mine).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&someone_else, theirs).await.unwrap(),
        SlotClaim::Running
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_archived_waiter_holds_no_place_in_line(pool: PgPool) {
    let slots = slots(&pool, 1);
    let [running, archived, next] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];
    assert_eq!(
        slots.claim(&person(), running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), archived).await.unwrap(),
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
        slots.claim(&person(), next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(slots.waiting(&person(), 10).await.unwrap(), vec![next]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_whose_only_waiter_is_archived_is_not_swept(pool: PgPool) {
    let slots = slots(&pool, 1);
    let [running, archived] = [session(&pool).await, session(&pool).await];
    assert_eq!(
        slots.claim(&person(), running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), archived).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    sqlx::query!(
        "UPDATE agent_session SET archived_by = 'user', archived_at = now() WHERE id = $1",
        archived.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(slots.waiting_users(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_slot_claimed_for_a_starting_sandbox_holds_before_its_turn_shows(pool: PgPool) {
    let slots = slots(&pool, 1);
    let starting = session(&pool).await;
    let next = session(&pool).await;
    assert_eq!(
        slots.claim(&person(), starting).await.unwrap(),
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
        slots.claim(&person(), next).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_slot_given_back_frees_it_and_a_waiter_keeps_its_place(pool: PgPool) {
    let slots = slots(&pool, 1);
    let [running, first, second] = [
        session(&pool).await,
        session(&pool).await,
        session(&pool).await,
    ];
    assert_eq!(
        slots.claim(&person(), running).await.unwrap(),
        SlotClaim::Running
    );
    assert_eq!(
        slots.claim(&person(), first).await.unwrap(),
        SlotClaim::Waiting { ahead: 0 }
    );
    assert_eq!(
        slots.claim(&person(), second).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );

    // The running one could not start its turn; the first waiter's wake
    // failed before it claimed, which gives back nothing it held.
    slots.give_back(running).await.unwrap();
    slots.give_back(first).await.unwrap();

    assert_eq!(
        slots.waiting(&person(), 10).await.unwrap(),
        vec![first, second]
    );
    assert_eq!(
        slots.claim(&person(), second).await.unwrap(),
        SlotClaim::Waiting { ahead: 1 }
    );
    assert_eq!(
        slots.claim(&person(), first).await.unwrap(),
        SlotClaim::Running
    );
}
