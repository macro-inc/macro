use std::sync::Mutex;

use chrono::{TimeDelta, TimeZone};
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use teammate_billing_core::{
    credits::{
        CreditDenial, CreditPauses, PayerPlan, PayerStanding, PayerStandings, Payers,
        RestoreReason, RestoreWakes,
    },
    ports::Clock,
};

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, 0, 0)
        .single()
        .unwrap()
}

fn pause(agent: &str, hour: u32) -> NewCreditPause {
    NewCreditPause {
        id: Uuid::now_v7(),
        agent: user(agent),
        denial: CreditDenial::AllowanceExhausted,
        paused_at: at(hour),
    }
}

fn restored(hour: u32, reason: RestoreReason) -> UsageRestored {
    UsageRestored {
        id: Uuid::now_v7(),
        restored_at: at(hour),
        reason,
        remaining_minor: Some(500),
    }
}

const AGENT: &str = "macro|agent@example.com";
const OTHER: &str = "macro|other@example.com";
const OWNER: &str = "macro|owner@example.com";

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn one_pause_is_open_per_teammate_until_it_closes(pool: PgPool) {
    let store = PgCreditPauses::new(pool);
    let first = pause(AGENT, 9);
    assert!(store.open(&first).await.unwrap());
    assert!(!store.open(&pause(AGENT, 10)).await.unwrap());
    assert!(store.open(&pause(OTHER, 10)).await.unwrap());
    let period = PayerPeriod {
        plan: PayerPlan::Business,
        period_start: at(1),
    };
    store.set_paused_period(first.id, &period).await.unwrap();

    let open = store.open_pauses().await.unwrap();
    assert_eq!(open.len(), 2);
    assert_eq!(
        open[0],
        CreditPause {
            id: first.id,
            agent: user(AGENT),
            denial: CreditDenial::AllowanceExhausted,
            paused_at: at(9),
            paused_period: Some(period),
        }
    );
    assert_eq!(open[1].paused_period, None);

    assert!(
        store
            .close(first.id, &restored(11, RestoreReason::CreditsAdded))
            .await
            .unwrap()
    );
    // Closed: a new refusal opens a new pause.
    assert!(store.open(&pause(AGENT, 12)).await.unwrap());
    assert_eq!(store.open_pauses().await.unwrap().len(), 2);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn of_two_replicas_closing_a_pause_one_does(pool: PgPool) {
    let store = PgCreditPauses::new(pool);
    let open = pause(AGENT, 9);
    store.open(&open).await.unwrap();
    let (first, second) = (
        restored(10, RestoreReason::CreditsAdded),
        restored(10, RestoreReason::AllowanceReset),
    );
    let (a, b) = tokio::join!(store.close(open.id, &first), store.close(open.id, &second));
    assert_eq!(
        u8::from(a.unwrap()) + u8::from(b.unwrap()),
        1,
        "exactly one close wins"
    );
    let events = store.restored(&user(AGENT), None, 10).await.unwrap();
    assert_eq!(events.len(), 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn a_wake_is_claimed_once_and_retried_after_its_backoff(pool: PgPool) {
    let store = PgCreditPauses::new(pool);
    let open = pause(AGENT, 9);
    store.open(&open).await.unwrap();
    // Open pauses owe no wake.
    assert!(store.claim_wakes(at(10), 10).await.unwrap().is_empty());
    store
        .close(open.id, &restored(10, RestoreReason::CreditsAdded))
        .await
        .unwrap();

    // Two replicas at once: one claims it.
    let (a, b) = tokio::join!(store.claim_wakes(at(10), 10), store.claim_wakes(at(10), 10));
    let claimed: Vec<_> = a.unwrap().into_iter().chain(b.unwrap()).collect();
    assert_eq!(
        claimed,
        vec![ClaimedWake {
            id: open.id,
            agent: user(AGENT),
            attempts: 1,
        }]
    );

    // The first attempt failed: due again two minutes later, not before.
    let after = |minutes| at(10) + TimeDelta::minutes(minutes);
    assert!(store.claim_wakes(after(1), 10).await.unwrap().is_empty());
    let again = store.claim_wakes(after(2), 10).await.unwrap();
    assert_eq!(again[0].attempts, 2);

    // Woken: never claimed again.
    store.woken(open.id, after(2)).await.unwrap();
    assert!(store.claim_wakes(after(600), 10).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn wakes_stop_after_the_last_attempt(pool: PgPool) {
    let store = PgCreditPauses::new(pool);
    let open = pause(AGENT, 9);
    store.open(&open).await.unwrap();
    store
        .close(open.id, &restored(10, RestoreReason::CreditsAdded))
        .await
        .unwrap();
    let mut now = at(10);
    for attempt in 1..=MAX_WAKE_ATTEMPTS {
        let claimed = store.claim_wakes(now, 10).await.unwrap();
        assert_eq!(claimed[0].attempts, attempt);
        now += TimeDelta::hours(2);
    }
    assert!(store.claim_wakes(now, 10).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn the_runtime_reads_its_own_closed_pauses_after_its_cursor(pool: PgPool) {
    let store = PgCreditPauses::new(pool);
    let mut closed = Vec::new();
    for (hour, reason) in [
        (9, RestoreReason::CreditsAdded),
        (11, RestoreReason::AllowanceReset),
        (13, RestoreReason::MonthRolledOver),
    ] {
        let open = pause(AGENT, hour);
        store.open(&open).await.unwrap();
        let event = restored(hour + 1, reason);
        assert!(store.close(open.id, &event).await.unwrap());
        closed.push(event);
    }
    // Open pauses and other teammates' are not events.
    store.open(&pause(AGENT, 15)).await.unwrap();
    let other = pause(OTHER, 9);
    store.open(&other).await.unwrap();
    store
        .close(other.id, &restored(10, RestoreReason::CreditsAdded))
        .await
        .unwrap();

    assert_eq!(
        store.restored(&user(AGENT), None, 10).await.unwrap(),
        closed
    );
    assert_eq!(
        store
            .restored(&user(AGENT), Some(closed[0].id), 10)
            .await
            .unwrap(),
        closed[1..]
    );
    assert_eq!(
        store.restored(&user(AGENT), None, 2).await.unwrap(),
        closed[..2]
    );
    assert!(
        store
            .restored(&user(AGENT), Some(closed[2].id), 10)
            .await
            .unwrap()
            .is_empty()
    );
}

struct FixedClock(DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

/// The team's owner pays for every teammate.
struct OwnerPays;

impl Payers for OwnerPays {
    async fn payer_of(
        &self,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(Some(user(OWNER)))
    }
}

/// The owner can spend again, in the period the pause began in.
struct Admitted;

impl PayerStandings for Admitted {
    async fn standing(
        &self,
        _payer: &MacroUserIdStr<'_>,
    ) -> Result<PayerStanding, rootcause::Report> {
        Ok(PayerStanding {
            admitted: true,
            period: Some(PayerPeriod {
                plan: PayerPlan::Premium,
                period_start: at(1),
            }),
            remaining_minor: Some(900),
        })
    }
}

#[derive(Default)]
struct Woken(Mutex<Vec<String>>);

impl RestoreWakes for Woken {
    async fn wake(&self, agent: &MacroUserIdStr<'static>) -> Result<(), rootcause::Report> {
        self.0.lock().unwrap().push(agent.as_ref().to_string());
        Ok(())
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team"))
)]
async fn a_sweep_over_the_table_restores_and_wakes_each_teammate_once(pool: PgPool) {
    let pauses = CreditPauses::new(
        PgCreditPauses::new(pool.clone()),
        OwnerPays,
        Admitted,
        FixedClock(at(10)),
    );
    let store = PgCreditPauses::new(pool);
    for agent in [AGENT, OTHER] {
        store.open(&pause(agent, 9)).await.unwrap();
    }
    let woken = Woken::default();

    let round = pauses.sweep(&woken).await.unwrap();
    assert_eq!(
        (round.open, round.payers, round.restored, round.woken),
        (2, 1, 2, 2)
    );
    let mut seen = woken.0.lock().unwrap().clone();
    seen.sort();
    assert_eq!(seen, vec![AGENT.to_string(), OTHER.to_string()]);
    let events = pauses.restored_since(&user(AGENT), None).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].reason, RestoreReason::CreditsAdded);
    assert_eq!(events[0].remaining_minor, Some(900));

    let round = pauses.sweep(&woken).await.unwrap();
    assert_eq!((round.open, round.woken), (0, 0));
    assert_eq!(woken.0.lock().unwrap().len(), 2);
}
