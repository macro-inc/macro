use std::sync::{Arc, Mutex};

use chrono::TimeZone;
use macro_user_id::cowlike::CowLike;

use super::*;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(month: u32, day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, month, day, 9, 0, 0)
        .single()
        .unwrap()
}

struct FixedClock(DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

#[derive(Debug, thiserror::Error)]
#[error("store failed")]
struct StoreFailed;

/// A pause as the fake store keeps it.
#[derive(Clone)]
struct Kept {
    pause: CreditPause,
    restored: Option<UsageRestored>,
    woken: bool,
    attempts: i32,
}

/// Pauses in memory; `closed_elsewhere` pauses lose every close, as if
/// another replica closed them first. Wakes are claimed at once (no
/// backoff), up to the attempt limit.
#[derive(Clone, Default)]
struct Store {
    kept: Arc<Mutex<Vec<Kept>>>,
    closed_elsewhere: Arc<Mutex<Vec<Uuid>>>,
}

impl Store {
    fn open_now(&self) -> Vec<CreditPause> {
        self.kept
            .lock()
            .unwrap()
            .iter()
            .filter(|kept| kept.restored.is_none())
            .map(|kept| kept.pause.clone())
            .collect()
    }
}

impl CreditPauseStore for Store {
    type Err = StoreFailed;

    async fn open(&self, pause: &NewCreditPause) -> Result<bool, StoreFailed> {
        let mut kept = self.kept.lock().unwrap();
        if kept
            .iter()
            .any(|kept| kept.restored.is_none() && kept.pause.agent == pause.agent)
        {
            return Ok(false);
        }
        kept.push(Kept {
            pause: CreditPause {
                id: pause.id,
                agent: pause.agent.clone(),
                denial: pause.denial,
                paused_at: pause.paused_at,
                paused_period: None,
            },
            restored: None,
            woken: false,
            attempts: 0,
        });
        Ok(true)
    }

    async fn set_paused_period(
        &self,
        pause: Uuid,
        period: &PayerPeriod,
    ) -> Result<(), StoreFailed> {
        for kept in self.kept.lock().unwrap().iter_mut() {
            if kept.pause.id == pause {
                kept.pause.paused_period = Some(*period);
            }
        }
        Ok(())
    }

    async fn open_pauses(&self) -> Result<Vec<CreditPause>, StoreFailed> {
        Ok(self.open_now())
    }

    async fn close(&self, pause: Uuid, restored: &UsageRestored) -> Result<bool, StoreFailed> {
        if self.closed_elsewhere.lock().unwrap().contains(&pause) {
            return Ok(false);
        }
        let mut kept = self.kept.lock().unwrap();
        match kept
            .iter_mut()
            .find(|kept| kept.pause.id == pause && kept.restored.is_none())
        {
            Some(kept) => {
                kept.restored = Some(*restored);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn claim_wakes(
        &self,
        _now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ClaimedWake>, StoreFailed> {
        let mut claimed = Vec::new();
        for kept in self.kept.lock().unwrap().iter_mut() {
            if kept.restored.is_some()
                && !kept.woken
                && kept.attempts < MAX_WAKE_ATTEMPTS
                && claimed.len() < usize::try_from(limit).unwrap()
            {
                kept.attempts += 1;
                claimed.push(ClaimedWake {
                    id: kept.pause.id,
                    agent: kept.pause.agent.clone(),
                    attempts: kept.attempts,
                });
            }
        }
        Ok(claimed)
    }

    async fn woken(&self, pause: Uuid, _at: DateTime<Utc>) -> Result<(), StoreFailed> {
        for kept in self.kept.lock().unwrap().iter_mut() {
            if kept.pause.id == pause {
                kept.woken = true;
            }
        }
        Ok(())
    }

    async fn restored(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<UsageRestored>, StoreFailed> {
        let mut events: Vec<UsageRestored> = self
            .kept
            .lock()
            .unwrap()
            .iter()
            .filter(|kept| kept.pause.agent.as_ref() == agent.as_ref())
            .filter_map(|kept| kept.restored)
            .filter(|event| after.is_none_or(|after| event.id > after))
            .collect();
        events.sort_by_key(|event| event.id);
        events.truncate(usize::try_from(limit).unwrap());
        Ok(events)
    }
}

/// Who pays for each teammate; a teammate with none is on no team.
#[derive(Clone, Default)]
struct Seats(Arc<Mutex<Vec<(String, String)>>>);

impl Seats {
    fn set(&self, agent: &str, payer: &str) {
        let mut seats = self.0.lock().unwrap();
        seats.retain(|(seated, _)| seated != agent);
        seats.push((agent.to_string(), payer.to_string()));
    }
}

impl Payers for Seats {
    async fn payer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|(seated, _)| seated == agent.as_ref())
            .map(|(_, payer)| user(payer)))
    }
}

/// Each payer's standing, and how often it was read; a payer with none fails
/// to read.
#[derive(Clone, Default)]
struct Standings {
    standings: Arc<Mutex<Vec<(String, PayerStanding)>>>,
    reads: Arc<Mutex<Vec<String>>>,
}

impl Standings {
    fn set(&self, payer: &str, standing: PayerStanding) {
        let mut standings = self.standings.lock().unwrap();
        standings.retain(|(of, _)| of != payer);
        standings.push((payer.to_string(), standing));
    }
}

impl PayerStandings for Standings {
    async fn standing(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> Result<PayerStanding, rootcause::Report> {
        self.reads.lock().unwrap().push(payer.as_ref().to_string());
        self.standings
            .lock()
            .unwrap()
            .iter()
            .find(|(of, _)| of == payer.as_ref())
            .map(|(_, standing)| *standing)
            .ok_or_else(|| rootcause::report!("billing unavailable"))
    }
}

/// Wakes, failing while `fail` is set.
#[derive(Clone, Default)]
struct Wakes {
    woken: Arc<Mutex<Vec<String>>>,
    fail: Arc<Mutex<bool>>,
}

impl RestoreWakes for Wakes {
    async fn wake(&self, agent: &MacroUserIdStr<'static>) -> Result<(), rootcause::Report> {
        if *self.fail.lock().unwrap() {
            return Err(rootcause::report!("operator down"));
        }
        self.woken.lock().unwrap().push(agent.as_ref().to_string());
        Ok(())
    }
}

const AGENT: &str = "macro|agent@example.com";
const OTHER: &str = "macro|other@example.com";
const CREATOR: &str = "macro|creator@example.com";
const OWNER: &str = "macro|owner@example.com";

fn period(plan: PayerPlan, start: DateTime<Utc>) -> PayerPeriod {
    PayerPeriod {
        plan,
        period_start: start,
    }
}

fn standing(admitted: bool, period: PayerPeriod) -> PayerStanding {
    PayerStanding {
        admitted,
        period: Some(period),
        remaining_minor: Some(if admitted { 250 } else { 0 }),
    }
}

struct Rig {
    store: Store,
    seats: Seats,
    standings: Standings,
    wakes: Wakes,
    pauses: CreditPauses<Store, Seats, Standings, FixedClock>,
}

fn rig(now: DateTime<Utc>) -> Rig {
    let (store, seats, standings) = (Store::default(), Seats::default(), Standings::default());
    Rig {
        pauses: CreditPauses::new(
            store.clone(),
            seats.clone(),
            standings.clone(),
            FixedClock(now),
        ),
        store,
        seats,
        standings,
        wakes: Wakes::default(),
    }
}

#[tokio::test]
async fn a_pause_keeps_the_payers_plan_and_a_second_refusal_opens_none() {
    let rig = rig(at(11, 10));
    rig.standings.set(
        CREATOR,
        standing(false, period(PayerPlan::Premium, at(11, 1))),
    );
    assert!(
        rig.pauses
            .paused(
                &user(AGENT),
                &user(CREATOR),
                CreditDenial::AllowanceExhausted
            )
            .await
            .unwrap()
    );
    assert!(
        !rig.pauses
            .paused(
                &user(AGENT),
                &user(CREATOR),
                CreditDenial::AllowanceExhausted
            )
            .await
            .unwrap()
    );
    let open = rig.store.open_now();
    assert_eq!(open.len(), 1);
    assert_eq!(
        open[0].paused_period,
        Some(period(PayerPlan::Premium, at(11, 1)))
    );
    // Only the pause that opened read the payer.
    assert_eq!(rig.standings.reads.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_payer_who_can_spend_again_closes_the_pause_once_and_wakes_the_teammate() {
    let rig = rig(at(11, 10));
    rig.seats.set(AGENT, CREATOR);
    rig.standings.set(
        CREATOR,
        standing(false, period(PayerPlan::Premium, at(11, 1))),
    );
    rig.pauses
        .paused(
            &user(AGENT),
            &user(CREATOR),
            CreditDenial::AllowanceExhausted,
        )
        .await
        .unwrap();

    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.open, round.still_paused, round.restored), (1, 1, 0));
    assert!(rig.wakes.woken.lock().unwrap().is_empty());

    rig.standings.set(
        CREATOR,
        standing(true, period(PayerPlan::Premium, at(11, 1))),
    );
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.open, round.restored, round.woken), (1, 1, 1));
    assert_eq!(*rig.wakes.woken.lock().unwrap(), vec![AGENT.to_string()]);
    let events = rig.pauses.restored_since(&user(AGENT), None).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].reason, RestoreReason::CreditsAdded);
    assert_eq!(events[0].remaining_minor, Some(250));

    // Restored and woken once: the next sweep has nothing to do.
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.open, round.restored, round.woken), (0, 0, 0));
    assert!(
        rig.pauses
            .restored_since(&user(AGENT), Some(events[0].id))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        rig.pauses
            .restored_since(&user(OTHER), None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_payer_is_asked_now_and_read_once_for_all_its_teammates() {
    let rig = rig(at(11, 10));
    // Paused under the creator, whose account then went: the team's owner
    // pays now.
    rig.standings.set(
        CREATOR,
        standing(false, period(PayerPlan::Premium, at(11, 1))),
    );
    for agent in [AGENT, OTHER] {
        rig.pauses
            .paused(
                &user(agent),
                &user(CREATOR),
                CreditDenial::AllowanceExhausted,
            )
            .await
            .unwrap();
        rig.seats.set(agent, OWNER);
    }
    rig.standings.reads.lock().unwrap().clear();
    rig.standings.set(
        OWNER,
        standing(true, period(PayerPlan::Business, at(11, 1))),
    );

    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.payers, round.restored, round.woken), (1, 2, 2));
    assert_eq!(
        *rig.standings.reads.lock().unwrap(),
        vec![OWNER.to_string()]
    );
}

#[tokio::test]
async fn a_pause_another_replica_closed_is_not_closed_again() {
    let rig = rig(at(11, 10));
    rig.seats.set(AGENT, CREATOR);
    rig.pauses
        .paused(
            &user(AGENT),
            &user(CREATOR),
            CreditDenial::AllowanceExhausted,
        )
        .await
        .unwrap();
    let id = rig.store.open_now()[0].id;
    rig.store.closed_elsewhere.lock().unwrap().push(id);
    rig.standings.set(
        CREATOR,
        standing(true, period(PayerPlan::Premium, at(11, 1))),
    );
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.open, round.restored, round.woken), (1, 0, 0));
}

#[tokio::test]
async fn a_failed_wake_is_retried_until_it_wakes_and_given_up_after_the_last_attempt() {
    let rig = rig(at(11, 10));
    for agent in [AGENT, OTHER] {
        rig.seats.set(agent, CREATOR);
        rig.pauses
            .paused(
                &user(agent),
                &user(CREATOR),
                CreditDenial::AllowanceExhausted,
            )
            .await
            .unwrap();
    }
    rig.standings.set(
        CREATOR,
        standing(true, period(PayerPlan::Premium, at(11, 1))),
    );
    *rig.wakes.fail.lock().unwrap() = true;
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.restored, round.woken, round.wake_failed), (2, 0, 2));

    // The operator is back: both are woken, once.
    *rig.wakes.fail.lock().unwrap() = false;
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!((round.woken, round.wake_failed), (2, 0));
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!(round.woken, 0);

    // A wake that keeps failing stops at the attempt limit.
    rig.seats.set(AGENT, CREATOR);
    rig.pauses
        .paused(
            &user(AGENT),
            &user(CREATOR),
            CreditDenial::AllowanceExhausted,
        )
        .await
        .unwrap();
    *rig.wakes.fail.lock().unwrap() = true;
    let mut attempts = 0;
    for _ in 0..MAX_WAKE_ATTEMPTS + 2 {
        attempts += rig.pauses.sweep(&rig.wakes).await.unwrap().wake_failed;
    }
    assert_eq!(attempts, usize::try_from(MAX_WAKE_ATTEMPTS).unwrap());
}

#[tokio::test]
async fn an_unreadable_payer_or_a_teammate_on_no_team_is_counted_and_left_open() {
    let rig = rig(at(11, 10));
    rig.seats.set(AGENT, CREATOR);
    for agent in [AGENT, OTHER] {
        rig.pauses
            .paused(
                &user(agent),
                &user(CREATOR),
                CreditDenial::AllowanceExhausted,
            )
            .await
            .unwrap();
    }
    // CREATOR's standing can't be read; OTHER is on no team.
    let round = rig.pauses.sweep(&rig.wakes).await.unwrap();
    assert_eq!(
        round,
        SweepRound {
            open: 2,
            payers: 1,
            unseated: 1,
            failed: 1,
            ..SweepRound::default()
        }
    );
    assert_eq!(rig.store.open_now().len(), 2);
}

fn pause(denial: CreditDenial, paused_period: Option<PayerPeriod>) -> CreditPause {
    CreditPause {
        id: Uuid::nil(),
        agent: user(AGENT),
        denial,
        paused_at: at(11, 28),
        paused_period,
    }
}

#[test]
fn a_new_period_on_the_same_plan_resets_and_anything_else_adds_credits() {
    let premium_november = period(PayerPlan::Premium, at(11, 1));
    let premium_december = period(PayerPlan::Premium, at(12, 1));
    let free_november = period(PayerPlan::Free, at(11, 1));
    let free_december = period(PayerPlan::Free, at(12, 1));
    let allowance = CreditDenial::AllowanceExhausted;
    let free = CreditDenial::FreeAllowanceExhausted;

    // Same plan, same period: credits.
    assert_eq!(
        restore_reason(
            &pause(allowance, Some(premium_november)),
            Some(&premium_november)
        ),
        RestoreReason::CreditsAdded
    );
    // Same plan, next period: the allowance, or the free month.
    assert_eq!(
        restore_reason(
            &pause(allowance, Some(premium_november)),
            Some(&premium_december)
        ),
        RestoreReason::AllowanceReset
    );
    assert_eq!(
        restore_reason(&pause(free, Some(free_november)), Some(&free_december)),
        RestoreReason::MonthRolledOver
    );
    // An upgrade starts a new period on another plan: credits, not a reset.
    let business_now = period(PayerPlan::Business, at(11, 29));
    assert_eq!(
        restore_reason(
            &pause(allowance, Some(premium_november)),
            Some(&business_now)
        ),
        RestoreReason::CreditsAdded
    );
    let premium_now = period(PayerPlan::Premium, at(11, 29));
    assert_eq!(
        restore_reason(&pause(free, Some(free_november)), Some(&premium_now)),
        RestoreReason::CreditsAdded
    );
    // No plan kept at the pause: a period begun since is a reset.
    assert_eq!(
        restore_reason(&pause(free, None), Some(&free_december)),
        RestoreReason::MonthRolledOver
    );
    assert_eq!(
        restore_reason(&pause(allowance, None), Some(&premium_november)),
        RestoreReason::CreditsAdded
    );
    // Not metered now: credits.
    assert_eq!(
        restore_reason(&pause(allowance, Some(premium_november)), None),
        RestoreReason::CreditsAdded
    );
}
