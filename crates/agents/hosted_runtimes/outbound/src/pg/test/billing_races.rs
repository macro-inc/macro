//! Billing races against the real repository: its row and billing locks, its
//! outbox and reservations, with a Stripe stand-in that models what the
//! `teams` adapter guarantees (durable receipts keyed by idempotency key, one
//! subscription guard that settles a change left pending, fencing on settle).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, Semaphore};

use super::*;
use hosted_runtimes_core::fakes::MovingClock;
use hosted_runtimes_core::lifecycle::SubscriptionItemId;
use hosted_runtimes_core::models::{
    Purchase, PurchaseBilling, PurchaseRequest, Quote, SubscriptionItem,
};
use hosted_runtimes_core::ports::{
    Billing as _, BillingError, ChargeStatus, ItemCharge, StaticFleetAttachment,
};
use hosted_runtimes_core::service::{Clock, ComputerError, ComputerService, TeamComputerRelease};
use hosted_runtimes_core::size::ComputerSize;

/// How the next add goes wrong.
#[derive(Debug, Clone, Copy)]
enum Fail {
    /// Stripe applied it (or not) and the answer was lost.
    LostAnswer { landed: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Receipt {
    /// Sent with an unknown outcome; `landed` is what Stripe really did.
    Pending {
        landed: bool,
    },
    Applied,
    NotApplied,
}

#[derive(Default)]
struct Subscription {
    /// (item, computer id), as the subscription holds them.
    items: Vec<(SubscriptionItemId, ComputerId)>,
    receipts: HashMap<String, Receipt>,
    next_item: u32,
}

/// The team subscription, as the `teams` adapter presents it.
#[derive(Default)]
struct Stripe {
    subscription: tokio::sync::Mutex<Subscription>,
    /// Every key an add or removal was sent with, in order.
    keys: Mutex<Vec<String>>,
    fail_next_add: Mutex<Option<Fail>>,
    /// While set, an add waits for a permit after taking the guard.
    gate: Mutex<Option<Arc<Semaphore>>>,
    /// Signalled when an add reaches the gate.
    entered: Notify,
    /// The team's subscription is in a trial.
    trialing: std::sync::atomic::AtomicBool,
    /// Stripe applies the next add, then its caller never hears back (the
    /// request future is dropped).
    hang_after_add: std::sync::atomic::AtomicBool,
}

impl Stripe {
    /// From now on, hold every add until the returned gate gives it a permit.
    fn gate(&self) -> Arc<Semaphore> {
        let gate = Arc::new(Semaphore::new(0));
        *self.gate.lock().unwrap() = Some(gate.clone());
        gate
    }

    async fn items_for(&self, computer_id: ComputerId) -> Vec<SubscriptionItemId> {
        self.subscription
            .lock()
            .await
            .items
            .iter()
            .filter(|(_, id)| *id == computer_id)
            .map(|(item, _)| item.clone())
            .collect()
    }

    fn keys(&self) -> Vec<String> {
        self.keys.lock().unwrap().clone()
    }

    /// What the subscription guard does on entry: settle every other
    /// pending change by whether it landed.
    fn settle_others(subscription: &mut Subscription, own: &str) {
        for (key, receipt) in subscription.receipts.iter_mut() {
            if let Receipt::Pending { landed } = *receipt
                && key != own
            {
                *receipt = if landed {
                    Receipt::Applied
                } else {
                    Receipt::NotApplied
                };
            }
        }
    }

    fn add_item(subscription: &mut Subscription, computer_id: ComputerId) -> SubscriptionItemId {
        subscription.next_item += 1;
        let item: SubscriptionItemId = format!("si_{}", subscription.next_item).parse().unwrap();
        subscription.items.push((item.clone(), computer_id));
        item
    }
}

/// The fake Stripe the service charges, shared with the test that inspects it.
#[derive(Clone)]
struct SharedStripe(Arc<Stripe>);

impl std::ops::Deref for SharedStripe {
    type Target = Stripe;

    fn deref(&self) -> &Stripe {
        &self.0
    }
}

impl hosted_runtimes_core::ports::Billing for SharedStripe {
    fn sales_available(&self) -> bool {
        true
    }

    async fn quote(&self, _team_id: Uuid, size: ComputerSize) -> Result<Quote, BillingError> {
        Ok(Quote {
            size,
            price_id: "price_standard".parse().unwrap(),
            amount: 2000,
            currency: "usd".to_owned(),
            interval: hosted_runtimes_core::models::BillingInterval::Month,
        })
    }

    async fn purchase_terms(
        &self,
        _team_id: Uuid,
        _sizes: &[ComputerSize],
        _billing: &hosted_runtimes_core::models::PurchaseBilling,
    ) -> Result<hosted_runtimes_core::models::PurchaseTerms, BillingError> {
        unimplemented!("no race test lists purchase offers")
    }

    async fn purchase_price(
        &self,
        team_id: Uuid,
        size: ComputerSize,
    ) -> Result<stripe::PriceId, BillingError> {
        self.require_paid_plan(team_id).await?;
        Ok(self.quote(team_id, size).await?.price_id)
    }

    async fn add_computer(
        &self,
        _team_id: Uuid,
        computer_id: ComputerId,
        _price_id: &stripe::PriceId,
        _extra_items: &[SubscriptionItem],
        _charge: ItemCharge,
        idempotency_key: &str,
    ) -> Result<SubscriptionItemId, BillingError> {
        let mut subscription = self.subscription.lock().await;
        Stripe::settle_others(&mut subscription, idempotency_key);
        self.keys.lock().unwrap().push(idempotency_key.to_owned());
        match subscription.receipts.get(idempotency_key).copied() {
            Some(Receipt::Applied) | Some(Receipt::Pending { landed: true }) => {
                subscription
                    .receipts
                    .insert(idempotency_key.to_owned(), Receipt::Applied);
                return subscription
                    .items
                    .iter()
                    .find(|(_, id)| *id == computer_id)
                    .map(|(item, _)| item.clone())
                    .ok_or_else(|| BillingError::Provider(rootcause::report!("item gone")));
            }
            Some(Receipt::NotApplied) => return Err(BillingError::PaymentFailed),
            Some(Receipt::Pending { landed: false }) | None => {}
        }
        let gate = self.gate.lock().unwrap().clone();
        if let Some(gate) = gate {
            self.entered.notify_one();
            gate.acquire().await.unwrap().forget();
        }
        let fail = self.fail_next_add.lock().unwrap().take();
        match fail {
            Some(Fail::LostAnswer { landed }) => {
                if landed {
                    Stripe::add_item(&mut subscription, computer_id);
                }
                subscription
                    .receipts
                    .insert(idempotency_key.to_owned(), Receipt::Pending { landed });
                Err(BillingError::Provider(rootcause::report!("answer lost")))
            }
            None => {
                let item = Stripe::add_item(&mut subscription, computer_id);
                subscription
                    .receipts
                    .insert(idempotency_key.to_owned(), Receipt::Applied);
                if self
                    .hang_after_add
                    .swap(false, std::sync::atomic::Ordering::SeqCst)
                {
                    drop(subscription);
                    self.entered.notify_one();
                    std::future::pending::<()>().await;
                }
                Ok(item)
            }
        }
    }

    async fn settle_computer_add(
        &self,
        _team_id: Uuid,
        computer_id: ComputerId,
        idempotency_key: &str,
    ) -> Result<Option<SubscriptionItemId>, BillingError> {
        let mut subscription = self.subscription.lock().await;
        Stripe::settle_others(&mut subscription, idempotency_key);
        let settled = match subscription.receipts.get(idempotency_key).copied() {
            Some(Receipt::Pending { landed: true }) | Some(Receipt::Applied) => Receipt::Applied,
            // Never sent: fenced, so a send still on its way never charges.
            Some(Receipt::Pending { landed: false }) | Some(Receipt::NotApplied) | None => {
                Receipt::NotApplied
            }
        };
        subscription
            .receipts
            .insert(idempotency_key.to_owned(), settled);
        Ok(subscription
            .items
            .iter()
            .find(|(_, id)| *id == computer_id)
            .map(|(item, _)| item.clone()))
    }

    async fn charge_status(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<ChargeStatus>, BillingError> {
        Ok(self
            .subscription
            .lock()
            .await
            .receipts
            .get(idempotency_key)
            .map(|receipt| match receipt {
                Receipt::Pending { .. } => ChargeStatus::Pending,
                Receipt::Applied => ChargeStatus::Applied,
                Receipt::NotApplied => ChargeStatus::NotApplied,
            }))
    }

    async fn computer_item(
        &self,
        _team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<Option<SubscriptionItemId>, BillingError> {
        Ok(self.items_for(computer_id).await.into_iter().next())
    }

    async fn refund_computer_purchase(
        &self,
        _team_id: Uuid,
        _computer_id: ComputerId,
        _idempotency_key: &str,
    ) -> Result<Option<hosted_runtimes_core::lifecycle::PurchaseRefund>, BillingError> {
        // No race here refunds a purchase.
        Ok(None)
    }

    async fn remove_computer(
        &self,
        _team_id: Uuid,
        subscription_item: &SubscriptionItemId,
        idempotency_key: &str,
    ) -> Result<(), BillingError> {
        let mut subscription = self.subscription.lock().await;
        Stripe::settle_others(&mut subscription, idempotency_key);
        self.keys.lock().unwrap().push(idempotency_key.to_owned());
        subscription
            .items
            .retain(|(item, _)| item != subscription_item);
        subscription
            .receipts
            .insert(idempotency_key.to_owned(), Receipt::Applied);
        Ok(())
    }

    async fn require_paid_plan(&self, _team_id: Uuid) -> Result<(), BillingError> {
        if self.trialing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(BillingError::TeamOnTrial);
        }
        Ok(())
    }

    async fn period_end(&self, _team_id: Uuid) -> Result<DateTime<Utc>, BillingError> {
        Ok(now() + Duration::days(20))
    }
}

type Service =
    ComputerService<PgComputerRepo, SharedStripe, Arc<MovingClock>, StaticFleetAttachment>;

async fn service(pool: PgPool, stripe: Arc<Stripe>) -> (Service, PgComputerRepo, Arc<MovingClock>) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool, policy());
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let clock = MovingClock::new();
    let service = ComputerService::new(
        repo.clone(),
        SharedStripe(stripe),
        clock.clone(),
        StaticFleetAttachment(hosted_runtimes_core::models::FleetAttachment::Attached),
    );
    (service, repo, clock)
}

fn purchase_request(key: &str) -> PurchaseRequest {
    PurchaseRequest {
        billing: PurchaseBilling::Stripe,
        purchase_key: PurchaseKey::try_new(key.to_owned()).unwrap(),
        team_id: TEAM,
        created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
        name: None,
        extra_items: vec![],
    }
}

/// Buy a computer through the service, so its item is on the subscription.
async fn buy(service: &Service, key: &str) -> ComputerId {
    match service.purchase(purchase_request(key)).await.unwrap() {
        Purchase::Ready(id) => id,
        other => panic!("expected a bought computer, got {other:?}"),
    }
}

async fn billing_of(repo: &PgComputerRepo, id: ComputerId) -> Billing {
    repo.get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap()
        .state
        .billing
}

/// Blocker B3: two admins restore the same computer at once. The second
/// waits for the first under the computer's billing guard, then finds it
/// already restored, so it never charges: one item, one charge.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_restores_charge_once(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let id = buy(&service, "buy-1").await;
    service.cancel(TEAM, id).await.unwrap();
    service.run_billing_effects().await.unwrap();
    clock.advance(Duration::days(21));
    changed(&repo, id, Event::BillingEnds, clock.now()).await;
    assert!(stripe.items_for(id).await.is_empty());

    let gate = stripe.gate();
    let service = Arc::new(service);
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.restore(TEAM, id).await }
    });
    stripe.entered.notified().await;
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.restore(TEAM, id).await }
    });
    // Give the second request time to check the state and reach the charge
    // too. With the billing guard it waits for the first instead, so it
    // never arrives and this times out.
    let _ = tokio::time::timeout(
        std::time::Duration::from_millis(500),
        stripe.entered.notified(),
    )
    .await;
    gate.add_permits(2);
    let outcomes = [first.await.unwrap(), second.await.unwrap()];

    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    let items = stripe.items_for(id).await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        billing_of(&repo, id).await,
        Billing::Active {
            subscription_item: items[0].clone()
        }
    );
}

/// Blocker B2: Cancel then Undo before the queued removal runs. Undo keeps
/// the item still on the subscription, and the removal, deciding under the
/// billing guard, sees the computer billed on it again and leaves it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn undo_before_the_queued_removal_keeps_the_item(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, _clock) = service(pool, stripe.clone()).await;
    let id = buy(&service, "buy-1").await;
    let [item] = stripe.items_for(id).await.try_into().unwrap();

    service.cancel(TEAM, id).await.unwrap();
    service.undo_cancel(TEAM, id).await.unwrap();
    service.run_billing_effects().await.unwrap();

    assert_eq!(stripe.items_for(id).await, std::slice::from_ref(&item));
    assert_eq!(
        billing_of(&repo, id).await,
        Billing::Active {
            subscription_item: item
        }
    );
    assert!(
        stripe
            .keys()
            .iter()
            .all(|key| !key.starts_with("computer-remove:"))
    );
}

/// Blocker B1: a restore whose answer was lost leaves a pending change. The
/// retry replays the same key rather than minting a new one, so the change
/// ends (here as never applied, then charged once by the replay), and a later
/// change is never refused because of it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lost_restore_answer_is_retried_on_the_same_key(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let id = buy(&service, "buy-1").await;
    service.cancel(TEAM, id).await.unwrap();
    service.run_billing_effects().await.unwrap();
    clock.advance(Duration::days(21));
    changed(&repo, id, Event::BillingEnds, clock.now()).await;

    *stripe.fail_next_add.lock().unwrap() = Some(Fail::LostAnswer { landed: false });
    assert!(service.restore(TEAM, id).await.is_err());
    service.restore(TEAM, id).await.unwrap();

    let restores: Vec<String> = stripe
        .keys()
        .into_iter()
        .filter(|key| key.starts_with("computer-restore:"))
        .collect();
    assert_eq!(restores.len(), 2);
    assert_eq!(restores[0], restores[1], "the retry reuses the key");
    assert_eq!(stripe.items_for(id).await.len(), 1);
    let receipts = &stripe.subscription.lock().await.receipts;
    assert!(
        receipts
            .values()
            .all(|receipt| !matches!(receipt, Receipt::Pending { .. })),
        "{receipts:?}"
    );
}

/// The purchase converts before it charges: while its charge is still in
/// flight the computer exists, charging, with its creation already leasable
/// by the fleet. Deleting the team then releases it; the release's fence
/// waits under the billing guard for the charge and takes back the item it
/// landed, so the team is left with no computer and no billing.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_deletion_during_a_charge_leaves_no_computer(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let gate = stripe.gate();
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let service = Arc::new(service);
    let purchase = tokio::spawn({
        let service = service.clone();
        async move { service.purchase(purchase_request("buy-1")).await }
    });
    stripe.entered.notified().await;

    let [computer] = &repo.list_for_team(TEAM).await.unwrap()[..] else {
        panic!("the computer exists while its charge runs");
    };
    let id = computer.id();
    assert!(matches!(
        billing_of(&repo, id).await,
        Billing::Charging {
            charger: hosted_runtimes_core::lifecycle::Charger::Request,
            ..
        }
    ));
    let creating = repo
        .lease_effects(
            hosted_runtimes_core::lifecycle::EffectWorker::Fleet,
            hosted_runtimes_core::ports::HostScope::Every,
            8,
            clock.now(),
            clock.now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert!(
        creating.iter().any(|pending| pending.computer_id == id
            && matches!(
                pending.effect,
                hosted_runtimes_core::lifecycle::Effect::Create { .. }
            )),
        "{creating:?}"
    );

    TeamComputerRelease::new(repo.clone(), clock.clone())
        .release_team(TEAM)
        .await
        .unwrap();
    // The fence blocks on the guard the charging request holds.
    let fence = tokio::spawn({
        let service = service.clone();
        async move { service.run_billing_effects().await }
    });
    gate.add_permits(1);
    let outcome = purchase.await.unwrap().unwrap();
    fence.await.unwrap().unwrap();
    while service.run_billing_effects().await.unwrap() > 0 {}

    assert_eq!(outcome, Purchase::Ready(id));
    assert!(repo.list_for_team(TEAM).await.unwrap().is_empty());
    assert!(repo.team_reservations(TEAM).await.unwrap().is_empty());
    assert!(stripe.items_for(id).await.is_empty());
    assert_eq!(
        stripe
            .keys()
            .iter()
            .filter(|key| key.starts_with("computer-add:"))
            .count(),
        1,
        "charged once"
    );
}

/// A purchase request that dies after its charge landed leaves the computer
/// charging; its takeover timer hands the charge to the billing worker,
/// whose replay under the same key bills the item that landed, once.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_request_that_dies_mid_charge_is_settled_by_the_billing_worker(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    stripe
        .hang_after_add
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let service = Arc::new(service);
    let purchase = tokio::spawn({
        let service = service.clone();
        async move { service.purchase(purchase_request("buy-1")).await }
    });
    stripe.entered.notified().await;
    purchase.abort();
    assert!(purchase.await.unwrap_err().is_cancelled());
    let [computer] = &repo.list_for_team(TEAM).await.unwrap()[..] else {
        panic!("the computer outlives its request");
    };
    let id = computer.id();

    clock.advance(hosted_runtimes_core::lifecycle::CHARGE_TAKEOVER);
    let due = repo
        .due_timers(
            hosted_runtimes_core::ports::HostScope::Every,
            clock.now(),
            8,
        )
        .await
        .unwrap();
    let takeover = due
        .into_iter()
        .find(|timer| {
            timer.computer_id == id
                && timer.kind == hosted_runtimes_core::lifecycle::TimerKind::ChargeUnsettled
        })
        .expect("the takeover timer is due");
    repo.fire_timer(takeover, None, clock.now()).await.unwrap();
    service.run_billing_effects().await.unwrap();

    let [item] = &stripe.items_for(id).await[..] else {
        panic!("one item");
    };
    assert_eq!(
        billing_of(&repo, id).await,
        Billing::Active {
            subscription_item: item.clone()
        }
    );
    assert_eq!(
        stripe.keys(),
        vec![format!("computer-add:{id}"), format!("computer-add:{id}")],
        "the replay reused the purchase's key"
    );
}

/// Should-fix S1 and S2: an expired reservation keeps holding capacity
/// until it settles, and settling it fences its charge, so a send still on
/// its way (another replica) cannot charge after the reservation is gone.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expired_reservation_settles_fenced_and_holds_capacity_until_then(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let reservation = reserve(&repo, standard(1)).await;
    clock.advance(Duration::minutes(16));
    // Sold 9 units; the expired reservation still holds one.
    for id in 2..=9 {
        reserve(&repo, NewReservation { ..standard(id) }).await;
    }
    assert!(matches!(
        repo.reserve(
            standard(10),
            clock.now(),
            clock.now() + Duration::minutes(15)
        )
        .await,
        Err(ReserveError::SoldOut)
    ));

    service.confirm_reservations().await.unwrap();
    assert!(repo.reservation(reservation.id).await.unwrap().is_none());
    // The late send from another replica finds its key fenced.
    assert!(matches!(
        SharedStripe(stripe.clone())
            .add_computer(
                TEAM,
                reservation.id,
                &"price_standard".parse().unwrap(),
                &[],
                ItemCharge::Prorated,
                &reservation.charge_key(),
            )
            .await,
        Err(BillingError::PaymentFailed)
    ));
    assert!(stripe.items_for(reservation.id).await.is_empty());
}

/// Blocker B3 and should-fix S8: reconcile removes items naming a computer
/// that is not billed on them (a duplicate, or one left by a restore whose
/// event was refused) and items naming no live computer, but never the item
/// a computer is billed on.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconcile_removes_items_no_computer_is_billed_on(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let billed = buy(&service, "buy-1").await;
    let canceled = buy(&service, "buy-2").await;
    service.cancel(TEAM, canceled).await.unwrap();
    let unknown = ComputerId::new_from_uuid(Uuid::from_u128(77));
    let (kept, duplicate, left, orphan) = {
        let mut subscription = stripe.subscription.lock().await;
        let kept = subscription.items[0].0.clone();
        let duplicate = Stripe::add_item(&mut subscription, billed);
        let left = subscription
            .items
            .iter()
            .find(|(_, id)| *id == canceled)
            .unwrap()
            .0
            .clone();
        let orphan = Stripe::add_item(&mut subscription, unknown);
        (kept, duplicate, left, orphan)
    };
    clock.advance(Duration::seconds(1));
    let observed = {
        let subscription = stripe.subscription.lock().await;
        hosted_runtimes_core::service::SubscriptionObserved {
            status: hosted_runtimes_core::service::SubscriptionStatus::Active,
            items: subscription
                .items
                .iter()
                .map(|(item, id)| hosted_runtimes_core::service::ObservedItem {
                    subscription_item: item.clone(),
                    computer_id: Some(*id),
                })
                .collect(),
            current_period_end: now() + Duration::days(20),
            observed_at: clock.now(),
        }
    };

    service.observe_subscription(TEAM, observed).await.unwrap();

    let remaining: Vec<SubscriptionItemId> = stripe
        .subscription
        .lock()
        .await
        .items
        .iter()
        .map(|(item, _)| item.clone())
        .collect();
    assert_eq!(remaining, std::slice::from_ref(&kept));
    for gone in [duplicate, left, orphan] {
        assert!(!remaining.contains(&gone));
    }
    assert_eq!(
        billing_of(&repo, billed).await,
        Billing::Active {
            subscription_item: kept
        }
    );
}

/// Wolf's rule: computers are for paying teams. A trialing team's purchase
/// is refused before anything is reserved or charged, and so are undo and
/// restore, even when an item is still on the subscription to reuse.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trialing_team_cannot_buy_undo_or_restore(pool: PgPool) {
    use std::sync::atomic::Ordering;
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let undone = buy(&service, "buy-1").await;
    let restored = buy(&service, "buy-2").await;
    service.cancel(TEAM, undone).await.unwrap();
    service.cancel(TEAM, restored).await.unwrap();
    service.run_billing_effects().await.unwrap();
    clock.advance(Duration::days(21));
    changed(&repo, restored, Event::BillingEnds, clock.now()).await;
    // Undo would reuse this item; the trial still refuses it.
    let leftover = {
        let mut subscription = stripe.subscription.lock().await;
        Stripe::add_item(&mut subscription, undone)
    };
    clock.advance(Duration::days(-20));
    let keys_before = stripe.keys().len();
    stripe.trialing.store(true, Ordering::SeqCst);

    let purchase = service.purchase(purchase_request("buy-3")).await;
    assert!(
        matches!(
            purchase,
            Err(ComputerError::Billing(BillingError::TeamOnTrial))
        ),
        "{purchase:?}"
    );
    assert!(repo.team_reservations(TEAM).await.unwrap().is_empty());
    assert!(matches!(
        service.undo_cancel(TEAM, undone).await,
        Err(ComputerError::Billing(BillingError::TeamOnTrial))
    ));
    clock.advance(Duration::days(20));
    assert!(matches!(
        service.restore(TEAM, restored).await,
        Err(ComputerError::Billing(BillingError::TeamOnTrial))
    ));

    assert_eq!(
        stripe.keys().len(),
        keys_before,
        "nothing was sent to Stripe"
    );
    assert_eq!(stripe.items_for(undone).await, [leftover]);
    assert!(stripe.items_for(restored).await.is_empty());
    assert_eq!(repo.list_for_team(TEAM).await.unwrap().len(), 2);
    assert!(matches!(
        billing_of(&repo, undone).await,
        Billing::EndsAt { .. }
    ));
    assert!(matches!(
        billing_of(&repo, restored).await,
        Billing::EndsAt { .. }
    ));
}

/// Review 2, NS2: a computer whose row no longer decodes (quarantined) still
/// has its queued item removal run, and it never stops the rest of the pass.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_quarantined_computer_neither_keeps_billing_nor_blocks_the_pass(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, _clock) = service(pool.clone(), stripe.clone()).await;
    let quarantined = buy(&service, "buy-1").await;
    let healthy = buy(&service, "buy-2").await;
    // The quarantined computer's removal is queued first.
    service.cancel(TEAM, quarantined).await.unwrap();
    service.cancel(TEAM, healthy).await.unwrap();
    sqlx::query!(
        "UPDATE hosted_runtime SET state = '{}'::jsonb WHERE id = $1",
        quarantined.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.get(quarantined)
            .await
            .unwrap()
            .unwrap()
            .healthy()
            .is_none()
    );

    service.run_billing_effects().await.unwrap();

    assert!(stripe.items_for(quarantined).await.is_empty());
    assert!(stripe.items_for(healthy).await.is_empty());
}

/// Review 2, NS1: a Restore whose charge went through but whose request was
/// dropped before the event applied. The webhook finishes the restore from
/// the paid item instead of stripping it, so a retry never charges again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dropped_restore_is_finished_by_reconcile_not_charged_twice(pool: PgPool) {
    let stripe = Arc::new(Stripe::default());
    let (service, repo, clock) = service(pool, stripe.clone()).await;
    let id = buy(&service, "buy-1").await;
    service.cancel(TEAM, id).await.unwrap();
    service.run_billing_effects().await.unwrap();
    clock.advance(Duration::days(21));
    changed(&repo, id, Event::BillingEnds, clock.now()).await;

    stripe
        .hang_after_add
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let service = Arc::new(service);
    let restore = tokio::spawn({
        let service = service.clone();
        async move { service.restore(TEAM, id).await }
    });
    stripe.entered.notified().await;
    restore.abort();
    let _ = restore.await;
    let [item] = stripe.items_for(id).await.try_into().unwrap();
    assert!(matches!(
        billing_of(&repo, id).await,
        Billing::EndsAt { .. }
    ));

    clock.advance(Duration::seconds(1));
    let observed = {
        let subscription = stripe.subscription.lock().await;
        hosted_runtimes_core::service::SubscriptionObserved {
            status: hosted_runtimes_core::service::SubscriptionStatus::Active,
            items: subscription
                .items
                .iter()
                .map(|(item, id)| hosted_runtimes_core::service::ObservedItem {
                    subscription_item: item.clone(),
                    computer_id: Some(*id),
                })
                .collect(),
            current_period_end: now() + Duration::days(20),
            observed_at: clock.now(),
        }
    };
    service.observe_subscription(TEAM, observed).await.unwrap();

    assert_eq!(stripe.items_for(id).await, std::slice::from_ref(&item));
    assert_eq!(
        billing_of(&repo, id).await,
        Billing::Active {
            subscription_item: item
        }
    );
    assert!(service.restore(TEAM, id).await.is_err(), "already restored");
    let restores = stripe
        .keys()
        .into_iter()
        .filter(|key| key.starts_with("computer-restore:"))
        .count();
    assert_eq!(restores, 1, "one charge for one restore");
}
