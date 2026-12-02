use super::*;

fn admin() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap()
}

#[tokio::test]
async fn purchase_offers_list_each_size_with_its_specs_and_no_price() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            awake_units: Some(1),
            ..FakeRepo::default()
        },
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    let offers = service.purchase_offers(TEAM, admin()).await.unwrap();

    assert_eq!(
        serde_json::to_value(&offers).unwrap(),
        serde_json::json!({
            "sizes": [{
                "size": "standard",
                "vcpus": 4,
                "memoryGb": 8,
                "diskGb": 100,
                "soldOut": false,
            }],
        })
    );
    assert_eq!(*service.plan.checks.lock().unwrap(), vec![TEAM]);
}

#[tokio::test]
async fn purchase_offers_are_refused_to_a_team_on_a_trial() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakePlan {
            on_trial: AtomicBool::new(true),
            ..FakePlan::default()
        },
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    assert!(matches!(
        service.purchase_offers(TEAM, admin()).await,
        Err(ComputerError::PaidPlan(PaidPlanError::TeamOnTrial))
    ));
}
