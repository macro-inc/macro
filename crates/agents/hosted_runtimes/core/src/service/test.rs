#![cfg_attr(not(test), allow(dead_code, unused_imports))]
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use uuid::Uuid;

use super::*;
use crate::fakes::{FakeRepo, FixedClock, HOST, MovingClock, TEAM, now};
use crate::lifecycle::{ComputerState, Effect, Phase, Power, TimerKind};
use crate::models::{ComputerStatusKind, FleetAttachment, Purchase, PurchaseKey, PurchaseRequest};
use crate::ports::StaticFleetAttachment;

#[cfg(test)]
mod first_start;
#[cfg(test)]
mod purchase_offer;
#[cfg(test)]
mod quarantine;
#[cfg(test)]
mod rollout;
#[cfg(test)]
mod runtime_update_downtime;
#[cfg(test)]
mod sold_resources;
#[cfg(test)]
mod status;

/// The team's plan: paid unless `on_trial`.
#[derive(Default)]
pub struct FakePlan {
    pub on_trial: AtomicBool,
    /// Teams checked, in order.
    pub checks: Mutex<Vec<Uuid>>,
}

impl PaidPlan for FakePlan {
    async fn require_paid_plan(&self, team_id: Uuid) -> Result<(), PaidPlanError> {
        self.checks.lock().unwrap().push(team_id);
        if self.on_trial.load(Ordering::SeqCst) {
            return Err(PaidPlanError::TeamOnTrial);
        }
        Ok(())
    }
}

pub fn admin() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap()
}

pub fn key(value: &str) -> PurchaseKey {
    PurchaseKey::try_new(value.to_owned()).unwrap()
}

/// A purchase of a standard computer with the buyer's `purchase_key`.
pub fn standard_purchase(purchase_key: &str) -> PurchaseRequest {
    PurchaseRequest {
        purchase_key: key(purchase_key),
        team_id: TEAM,
        created_by: admin(),
        name: None,
    }
}

/// A standard computer of the team in `phase`.
pub fn computer(id: ComputerId, phase: Phase) -> Computer {
    Computer {
        id,
        team_id: TEAM,
        name: ComputerName::try_new("Build box").unwrap(),
        resources: crate::spec::ComputerResources {
            vcpus: crate::spec::Vcpus::new(4),
            memory_gib: crate::spec::MemoryGib::new(8),
            disk_gib: crate::spec::DiskGib::new(100),
        },
        catalog_entry: crate::spec::CatalogEntryId::try_new("standard@2026-11".to_owned()).unwrap(),
        host: HOST,
        state: ComputerState {
            phase,
            power: Power::On,
            macrod_connected: false,
            provision_traceparent: None,
            setup: None,
            macrod_misses: 0,
            recent_crashes: vec![],
            power_on_requested: false,
            capacity_wait: None,
            retried_by_team: false,
            failure: None,
            awaiting_agent: false,
            first_start_failures: 0,
            agent_handed_over: false,
        },
        harness_id: None,
        created_by: admin(),
        created_at: now() - chrono::Duration::days(30),
        enrolled_at: Some(now() - chrono::Duration::days(30)),
        hibernated_at: None,
        setup_completed_at: None,
        default_agent_id: None,
        image: None,
        enrollment_generation: Default::default(),
    }
}

fn service_with(
    repo: FakeRepo,
    plan: FakePlan,
) -> ComputerService<FakeRepo, FakePlan, FixedClock, StaticFleetAttachment> {
    ComputerService::new(
        repo,
        plan,
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
}

fn effects_of(repo: &FakeRepo, computer_id: ComputerId) -> Vec<Effect> {
    repo.effects
        .lock()
        .unwrap()
        .iter()
        .filter(|pending| pending.computer_id == computer_id)
        .map(|pending| pending.effect.clone())
        .collect()
}

#[tokio::test]
async fn a_purchase_checks_the_plan_charges_nothing_and_provisions() {
    let service = service_with(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan::default(),
    );

    let purchase = service
        .purchase(PurchaseRequest {
            name: Some("Ada".to_owned()),
            ..standard_purchase("buy-dialog-1")
        })
        .await
        .unwrap();
    let Purchase::Ready(computer_id) = purchase else {
        panic!("expected a ready purchase, got {purchase:?}");
    };

    assert_eq!(*service.plan.checks.lock().unwrap(), vec![TEAM]);
    let stored = service
        .repo
        .get(computer_id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(stored.catalog_entry.as_str(), "standard@2026-11");
    assert!(service.repo.reservations.lock().unwrap().is_empty());
    let status = service.status(TEAM, computer_id).await.unwrap();
    assert_eq!(status.name.as_str(), "Ada");
    assert_eq!(status.status, ComputerStatusKind::SettingUp);
    assert_eq!(
        status.setup.map(|setup| setup.step),
        Some(crate::models::SetupStep::Creating)
    );
    assert!(matches!(
        effects_of(&service.repo, computer_id).first(),
        Some(Effect::Create { .. })
    ));
}

#[tokio::test]
async fn a_team_on_a_trial_is_refused_before_anything_is_reserved() {
    let service = service_with(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan {
            on_trial: AtomicBool::new(true),
            ..FakePlan::default()
        },
    );

    let refused = service.purchase(standard_purchase("buy-dialog-1")).await;

    assert!(matches!(
        refused,
        Err(ComputerError::PaidPlan(PaidPlanError::TeamOnTrial))
    ));
    assert_eq!(*service.repo.reserve_calls.lock().unwrap(), 0);
    assert!(service.list(TEAM).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_retried_purchase_with_the_same_key_never_buys_twice() {
    let service = service_with(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan::default(),
    );

    let first = service
        .purchase(standard_purchase("buy-dialog-1"))
        .await
        .unwrap();
    let again = service
        .purchase(standard_purchase("buy-dialog-1"))
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(service.list(TEAM).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_used_purchase_key_from_another_team_is_a_conflict() {
    let service = service_with(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan::default(),
    );
    service
        .purchase(standard_purchase("buy-dialog-1"))
        .await
        .unwrap();

    let other_team = service
        .purchase(PurchaseRequest {
            team_id: Uuid::from_u128(2),
            ..standard_purchase("buy-dialog-1")
        })
        .await;

    assert!(matches!(
        other_team,
        Err(ComputerError::PurchaseKeyConflict)
    ));
    assert_eq!(service.list(TEAM).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_sold_out_computer_reserves_nothing() {
    let service = service_with(FakeRepo::default(), FakePlan::default());

    let result = service.purchase(standard_purchase("buy-dialog-1")).await;

    assert!(matches!(result, Err(ComputerError::SoldOut)));
    assert!(service.list(TEAM).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_reservation_not_converted_is_purchasing_until_the_confirm_worker_converts_it() {
    let clock = MovingClock::new();
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            convert_fails: AtomicBool::new(true),
            ..FakeRepo::default()
        },
        FakePlan::default(),
        clock.clone(),
        StaticFleetAttachment(FleetAttachment::Attached),
    );
    let Purchase::Confirming(computer_id) = service
        .purchase(standard_purchase("buy-dialog-1"))
        .await
        .unwrap()
    else {
        panic!("expected a confirming purchase");
    };

    assert!(matches!(
        service
            .release_now(TEAM, computer_id, "Macro computer")
            .await,
        Err(ComputerError::NotPurchased)
    ));
    assert!(matches!(
        service.set_power(TEAM, computer_id, false).await,
        Err(ComputerError::NotPurchased)
    ));
    let listed = service.list(TEAM).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, ComputerStatusKind::Purchasing);
    assert!(matches!(
        service.status(Uuid::from_u128(2), computer_id).await,
        Err(ComputerError::NotFound)
    ));

    service.repo.convert_fails.store(false, Ordering::SeqCst);
    clock.advance(CONFIRM_DELAY);
    assert_eq!(service.confirm_reservations().await.unwrap(), 1);
    assert_eq!(
        service
            .purchase(standard_purchase("buy-dialog-1"))
            .await
            .unwrap(),
        Purchase::Ready(computer_id)
    );
}

#[tokio::test]
async fn release_now_needs_the_name_and_destroys_once() {
    let computer_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let repo = FakeRepo::default();
    repo.computers
        .lock()
        .unwrap()
        .insert(computer_id, computer(computer_id, Phase::Running));
    let service = service_with(repo, FakePlan::default());

    assert!(matches!(
        service.release_now(TEAM, computer_id, "wrong").await,
        Err(ComputerError::ConfirmationMismatch)
    ));
    let status = service
        .release_now(TEAM, computer_id, "Build box")
        .await
        .unwrap();
    assert_eq!(status.status, ComputerStatusKind::Released);
    assert!(matches!(
        service.release_now(TEAM, computer_id, "Build box").await,
        Err(ComputerError::Rejected(Rejected::Released))
    ));
    assert_eq!(
        effects_of(&service.repo, computer_id),
        vec![Effect::Destroy { host: HOST }, Effect::RevokeHarness]
    );
}

#[tokio::test]
async fn a_released_computer_is_no_longer_listed_for_its_team() {
    let running = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let released = ComputerId::new_from_uuid(Uuid::from_u128(2));
    let repo = FakeRepo::default();
    repo.computers
        .lock()
        .unwrap()
        .insert(running, computer(running, Phase::Running));
    repo.computers
        .lock()
        .unwrap()
        .insert(released, computer(released, Phase::Running));
    let service = service_with(repo, FakePlan::default());
    service
        .release_now(TEAM, released, "Build box")
        .await
        .unwrap();

    let listed: Vec<ComputerId> = service
        .list(TEAM)
        .await
        .unwrap()
        .iter()
        .map(|status| status.id)
        .collect();
    assert_eq!(listed, vec![running]);
    // The row stays: it still answers for itself.
    assert_eq!(
        service.status(TEAM, released).await.unwrap().status,
        ComputerStatusKind::Released
    );
}

#[tokio::test]
async fn deleting_a_team_releases_its_computers_and_drops_its_reservations() {
    let computer_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let repo = FakeRepo {
        sold_units: 9,
        convert_fails: AtomicBool::new(true),
        ..FakeRepo::default()
    };
    repo.computers
        .lock()
        .unwrap()
        .insert(computer_id, computer(computer_id, Phase::Running));
    let service = service_with(repo, FakePlan::default());
    let Purchase::Confirming(pending) = service
        .purchase(standard_purchase("buy-dialog-1"))
        .await
        .unwrap()
    else {
        panic!("expected a confirming purchase");
    };

    team_release::release_team(&service.repo, &FixedClock, TEAM)
        .await
        .unwrap();

    assert_eq!(
        effects_of(&service.repo, computer_id),
        vec![Effect::Destroy { host: HOST }, Effect::RevokeHarness]
    );
    assert!(service.repo.reservation(pending).await.unwrap().is_none());
    assert!(service.list(TEAM).await.unwrap().is_empty());
}

#[tokio::test]
async fn retry_a_computer_that_gave_up_restarts_it() {
    let computer_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let repo = FakeRepo::default();
    repo.computers.lock().unwrap().insert(
        computer_id,
        computer(
            computer_id,
            Phase::Crashed {
                restarts: 3,
                retry: None,
            },
        ),
    );
    let service = service_with(repo, FakePlan::default());

    let status = service.retry(TEAM, computer_id).await.unwrap();

    assert_eq!(status.status, ComputerStatusKind::Starting);
    assert_eq!(
        effects_of(&service.repo, computer_id),
        vec![
            Effect::Restart { host: HOST },
            Effect::ScheduleTimer {
                kind: TimerKind::MacrodMissing,
                at: now() + crate::lifecycle::MACROD_GRACE,
            },
        ]
    );
}

#[tokio::test]
async fn retry_a_running_computer_is_rejected_by_the_lifecycle() {
    let computer_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let repo = FakeRepo::default();
    repo.computers
        .lock()
        .unwrap()
        .insert(computer_id, computer(computer_id, Phase::Running));
    let service = service_with(repo, FakePlan::default());

    let result = service.retry(TEAM, computer_id).await;

    assert!(matches!(
        result,
        Err(ComputerError::Rejected(Rejected::NotFailed))
    ));
    assert!(service.repo.effects.lock().unwrap().is_empty());
}

#[tokio::test]
async fn other_teams_cannot_see_or_change_a_computer() {
    let computer_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let repo = FakeRepo::default();
    repo.computers
        .lock()
        .unwrap()
        .insert(computer_id, computer(computer_id, Phase::Running));
    let service = service_with(repo, FakePlan::default());
    let other = Uuid::from_u128(2);

    assert!(matches!(
        service.status(other, computer_id).await,
        Err(ComputerError::NotFound)
    ));
    assert!(matches!(
        service.set_power(other, computer_id, false).await,
        Err(ComputerError::NotFound)
    ));
    assert!(matches!(
        service.retry(other, computer_id).await,
        Err(ComputerError::NotFound)
    ));
    assert!(service.list(other).await.unwrap().is_empty());
    assert!(service.repo.events.lock().unwrap().is_empty());
}

#[cfg(test)]
mod capacity;

#[cfg(test)]
mod waiting;

pub mod availability;
