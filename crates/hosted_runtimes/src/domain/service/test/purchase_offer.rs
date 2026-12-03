use super::*;
use crate::domain::models::{CardBrand, PaymentCard, PurchaseOffer};

struct TeamCompPolicy;

impl CompPolicy for TeamCompPolicy {
    type Err = std::convert::Infallible;

    async fn comp_reason(&self, team_id: Uuid) -> Result<Option<String>, Self::Err> {
        Ok((team_id == TEAM).then(|| "internal team".to_owned()))
    }
}

fn admin() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap()
}

fn visa() -> PaymentCard {
    PaymentCard {
        brand: CardBrand::Visa,
        last4: "4242".into(),
    }
}

#[tokio::test]
async fn the_purchase_offer_says_what_the_computer_charges_today_from_one_billing_read() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 12,
            awake_units: Some(4),
            ..FakeRepo::default()
        },
        FakeBilling {
            card: Some(visa()),
            ..FakeBilling::default()
        },
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    let purchase_offer = service.purchase_offer(TEAM, admin()).await.unwrap();

    assert_eq!(
        *service.billing.calls.lock().unwrap(),
        vec!["purchase_terms"]
    );
    let offer = service.offer_for(TEAM, admin()).await.unwrap();
    assert_eq!(
        purchase_offer,
        PurchaseOffer {
            due_today: offer.quote.amount / 3,
            offer,
            renews_at: DateTime::from_timestamp(1_802_678_400, 0).unwrap(),
            card: Some(visa()),
        }
    );
}

#[tokio::test]
async fn a_comped_purchase_offer_charges_nothing_today_or_later() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        // The team has a card, but a comped purchase charges none.
        FakeBilling {
            card: Some(visa()),
            ..FakeBilling::default()
        },
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_comp_policy(TeamCompPolicy)
    .with_rollout(rollout::enabled_rollout());

    let offer = service.purchase_offer(TEAM, admin()).await.unwrap();

    assert_eq!((offer.offer.quote.amount, offer.due_today), (0, 0));
    assert_eq!(offer.card, None);
}

#[tokio::test]
async fn the_purchase_offer_keeps_the_offers_fields_and_adds_its_own() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            awake_units: Some(1),
            ..FakeRepo::default()
        },
        FakeBilling {
            card: Some(visa()),
            ..FakeBilling::default()
        },
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    let offer = service.offer_for(TEAM, admin()).await.unwrap();
    let purchase_offer = service.purchase_offer(TEAM, admin()).await.unwrap();

    let mut expected = serde_json::to_value(&offer).unwrap();
    expected["dueToday"] = serde_json::json!(666);
    expected["renewsAt"] = serde_json::json!("2027-02-15T08:00:00Z");
    expected["card"] = serde_json::json!({ "brand": "visa", "last4": "4242" });
    assert_eq!(serde_json::to_value(&purchase_offer).unwrap(), expected);
}

#[tokio::test]
async fn the_purchase_offer_refuses_what_the_offer_refuses() {
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        FakeBilling {
            no_subscription: true,
            ..FakeBilling::default()
        },
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_rollout(rollout::enabled_rollout());

    assert!(matches!(
        service.purchase_offer(TEAM, admin()).await,
        Err(ComputerError::Billing(BillingError::NoSubscription))
    ));
}
