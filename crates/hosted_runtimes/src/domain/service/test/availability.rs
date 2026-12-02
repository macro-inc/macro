use super::*;
use crate::domain::models::FleetAttachment;
use crate::domain::ports::StaticFleetAttachment;

#[tokio::test]
async fn detached_fleet_precedes_missing_rows_and_all_side_effects() {
    let service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Detached),
    )
    .with_rollout(rollout::enabled_rollout());
    let id = ComputerId::new_from_uuid(Uuid::now_v7());
    assert!(matches!(
        service.status(TEAM, id).await,
        Err(ComputerError::FleetUnavailable(_))
    ));
    assert!(matches!(
        service
            .purchase(PurchaseRequest {
                purchase_key: key("buy-dialog-1"),
                team_id: TEAM,
                created_by: MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
                size: ComputerSize::Standard,
                name: None,
            })
            .await,
        Err(ComputerError::FleetUnavailable(_))
    ));
    assert!(service.repo.computers.lock().unwrap().is_empty());
    assert!(service.repo.events.lock().unwrap().is_empty());
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_catalog_needs_no_fleet() {
    let service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Detached),
    );
    assert_eq!(service.catalog().len(), 3);
    assert!(service.size_spec(ComputerSize::Standard).is_ok());
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

pub(crate) type RouterService =
    ComputerService<FakeRepo, FakePlan, FixedClock, crate::domain::ports::StaticFleetAttachment>;

pub(crate) async fn detached_router_service(
    rollout_enabled: bool,
) -> (std::sync::Arc<RouterService>, ComputerId) {
    let repo = FakeRepo {
        sold_units: 9,
        ..FakeRepo::default()
    };
    let id = ComputerId::new_from_uuid(Uuid::now_v7());
    repo.computers
        .lock()
        .unwrap()
        .insert(id, super::computer(id, Phase::Running));
    repo.events.lock().unwrap().clear();
    repo.effects.lock().unwrap().clear();
    let mut service = ComputerService::new(
        repo,
        FakePlan::default(),
        FixedClock,
        crate::domain::ports::StaticFleetAttachment(
            crate::domain::models::FleetAttachment::Detached,
        ),
    );
    if rollout_enabled {
        service = service.with_rollout(rollout::enabled_rollout());
    }
    (std::sync::Arc::new(service), id)
}

/// The teams whose plan a router test's service read, in order.
pub(crate) fn plan_checks(service: &RouterService) -> Vec<Uuid> {
    service.plan.checks.lock().unwrap().clone()
}

pub(crate) fn assert_no_http_work(service: &RouterService) {
    assert_eq!(service.repo.computers.lock().unwrap().len(), 1);
    assert_eq!(*service.repo.reserve_calls.lock().unwrap(), 0);
    assert!(service.repo.events.lock().unwrap().is_empty());
    assert!(service.repo.effects.lock().unwrap().is_empty());
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn attachment_gate_checks_presence_without_repository_calls() {
    let mut service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Detached),
    );

    assert!(matches!(
        service.require_attached().await,
        Err(ComputerError::FleetUnavailable(_))
    ));
    assert_eq!(
        service.repo.calls.load(std::sync::atomic::Ordering::SeqCst),
        0
    );

    service.attachment = StaticFleetAttachment(FleetAttachment::Attached);
    assert!(service.require_attached().await.is_ok());
    assert_eq!(
        service.repo.calls.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}
