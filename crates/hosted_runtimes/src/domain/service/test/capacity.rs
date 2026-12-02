use super::*;

proptest::proptest! {
    #[test]
    fn reservations_never_exceed_sold_capacity(purchases in 0_usize..24) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let service = ComputerService::new(
                FakeRepo { sold_units: 9, ..FakeRepo::default() },
                FakeBilling::default(), FixedClock,
                StaticFleetAttachment(FleetAttachment::Attached),
            );
            for index in 0..purchases {
                let _ = service.purchase(PurchaseRequest {
                    billing: PurchaseBilling::Comped { reason: "capacity test".to_owned() },
                    purchase_key: key(&format!("buy-dialog-{index}")),
                    team_id: TEAM,
                    created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
                    name: None, extra_items: vec![],
                }).await;
                let computers = service.repo.computers.lock().unwrap();
                let reserved: u32 = computers.values()
                    .filter(|c| c.state.is_live())
                    .map(|c| c.resources.units()).sum();
                proptest::prop_assert!(reserved <= 9);
            }
            Ok(())
        })?;
    }
}

#[tokio::test]
async fn the_offer_is_sold_out_while_no_host_can_sell_a_computer() {
    // (awake units, sold units) → whether the computer is sold out.
    let cases = [
        ((4, 12), false),
        ((1, 1), false),
        ((4, 0), true),
        ((0, 0), true),
    ];
    for ((awake_units, sold_units), sold_out) in cases {
        let service = ComputerService::new(
            FakeRepo {
                sold_units,
                awake_units: Some(awake_units),
                ..FakeRepo::default()
            },
            FakeBilling::default(),
            FixedClock,
            StaticFleetAttachment(FleetAttachment::Attached),
        )
        .with_rollout(rollout::enabled_rollout());
        let offer = service
            .offer_for(
                TEAM,
                MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            offer.sold_out, sold_out,
            "awake {awake_units}, sold {sold_units}"
        );
        assert_eq!((offer.vcpus, offer.memory_gb, offer.disk_gb), (4, 8, 100));
    }
}

#[tokio::test]
async fn a_host_that_cannot_run_a_computer_awake_sells_none() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            awake_units: Some(0),
            ..FakeRepo::default()
        },
        FakeBilling::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    let bought = service.purchase(standard_purchase("buy-dialog-1")).await;
    assert!(matches!(bought, Err(ComputerError::SoldOut)));
    assert!(service.repo.reservations.lock().unwrap().is_empty());
    assert!(service.billing.adds.lock().unwrap().is_empty());
}
