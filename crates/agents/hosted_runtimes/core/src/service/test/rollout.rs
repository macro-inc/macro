use super::*;
use crate::rollout::{ComputerRollout, ENABLE_MACRO_COMPUTERS};
use macro_user_id::user_id::MacroUserIdStr;
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_outbound::fake::FakeFeatureFlags,
};

pub(crate) fn enabled_rollout() -> ComputerRollout {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
        Ok(FlagSnapshot::new([(
            ENABLE_MACRO_COMPUTERS.into(),
            FlagValue::Boolean(true),
        )])),
    );
    ComputerRollout::new(flags)
}

fn disabled_rollout() -> ComputerRollout {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
        Ok(FlagSnapshot::new([(
            ENABLE_MACRO_COMPUTERS.into(),
            FlagValue::Boolean(false),
        )])),
    );
    ComputerRollout::new(flags)
}

#[tokio::test]
async fn purchase_for_team_refuses_flag_off_before_reserving() {
    let service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(disabled_rollout());
    let result = service
        .purchase_for_team(PurchaseRequest {
            purchase_key: key("buy-dialog-1"),
            team_id: TEAM,
            created_by: MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
            name: None,
        })
        .await;
    assert!(matches!(result, Err(ComputerError::RolloutDisabled)));
    assert!(service.repo.computers.lock().unwrap().is_empty());
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn offers_refuse_flag_off_before_the_plan_is_read() {
    let service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(disabled_rollout());
    assert!(matches!(
        service
            .offer_for(
                TEAM,
                MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap()
            )
            .await,
        Err(ComputerError::RolloutDisabled)
    ));
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

async fn existing_computer_with_flag_off() -> (
    ComputerService<FakeRepo, FakePlan, FixedClock, StaticFleetAttachment>,
    ComputerId,
) {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(disabled_rollout());
    let id = service
        .purchase(PurchaseRequest {
            purchase_key: key("buy-dialog-1"),
            team_id: TEAM,
            created_by: MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
            name: Some("Build box".to_owned()),
        })
        .await
        .unwrap()
        .computer_id();
    (service, id)
}

#[tokio::test]
async fn list_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    assert_eq!(service.list(TEAM).await.unwrap()[0].id, id);
}

#[tokio::test]
async fn status_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    assert_eq!(service.status(TEAM, id).await.unwrap().id, id);
}

#[tokio::test]
async fn power_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    assert!(!service.set_power(TEAM, id, false).await.unwrap().powered_on);
}

#[tokio::test]
async fn retry_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    service
        .repo
        .computers
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .state
        .phase = Phase::Crashed {
        restarts: 3,
        retry: None,
    };
    service.retry(TEAM, id).await.unwrap();
}

#[tokio::test]
async fn setup_complete_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    service.complete_setup(TEAM, id).await.unwrap();
    assert!(
        service.repo.computers.lock().unwrap()[&id]
            .setup_completed_at
            .is_some()
    );
}

#[tokio::test]
async fn release_remains_available_with_flag_off() {
    let (service, id) = existing_computer_with_flag_off().await;
    assert_eq!(
        service
            .release_now(TEAM, id, "Build box")
            .await
            .unwrap()
            .status,
        crate::models::ComputerStatusKind::Released
    );
}
