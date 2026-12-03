use super::*;
use crate::domain::models::{AutoReloadSnapshot, Entitlement, PlanTier};
use futures::StreamExt as _;
use macro_user_id::cowlike::CowLike as _;
use macro_uuid::Uuid;
use std::sync::atomic::{AtomicUsize, Ordering};

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

/// A position with the fields routing and the client read.
fn position(
    of: &MacroUserIdStr<'static>,
    payer: &MacroUserIdStr<'static>,
    seats: u32,
    used_cents: i64,
    remaining_cents: i64,
) -> UsageSnapshot {
    let period_start = Utc::now() - chrono::TimeDelta::days(3);
    UsageSnapshot {
        tier: PlanTier::Premium,
        unlimited: false,
        payer: payer.clone(),
        can_manage_billing: of == payer,
        seats,
        period_start,
        period_end: period_start + chrono::TimeDelta::days(30),
        included_cents: 2_000,
        used_cents,
        credits_consumed_cents: 0,
        credit_balance_cents: 0,
        credits_shared_with_team: seats > 1,
        overage_enabled: false,
        overage_limit_cents: 0,
        overage_charged_cents: 0,
        overage_suspended: false,
        auto_reload: AutoReloadSnapshot {
            minimum_balance_cents: 0,
            target_balance_cents: 0,
            monthly_spend_limit_cents: None,
            monthly_budget: None,
            suspended: false,
            active: false,
        },
        uncovered_cents: 0,
        remaining_cents,
        blocked_reason: None,
        credit_purchase: None,
    }
}

/// Positions by user, as the billing service would compute them now.
#[derive(Clone, Default)]
struct FakeSnapshots {
    positions: Arc<Mutex<HashMap<String, UsageSnapshot>>>,
    reads: Arc<Mutex<HashMap<String, usize>>>,
}

impl FakeSnapshots {
    fn set(&self, snapshot: UsageSnapshot, of: &MacroUserIdStr<'static>) {
        self.positions
            .lock()
            .unwrap()
            .insert(of.to_string(), snapshot);
    }

    fn reads(&self, of: &MacroUserIdStr<'static>) -> usize {
        self.reads
            .lock()
            .unwrap()
            .get(&of.to_string())
            .copied()
            .unwrap_or(0)
    }
}

impl UsageSnapshotReader for FakeSnapshots {
    async fn snapshot(&self, user: &MacroUserIdStr<'_>) -> Result<UsageSnapshot> {
        *self
            .reads
            .lock()
            .unwrap()
            .entry(user.to_string())
            .or_default() += 1;
        Ok(self
            .positions
            .lock()
            .unwrap()
            .get(&user.to_string())
            .cloned()
            .expect("a position for every subscriber"))
    }
}

/// Entitlements for routing a seat's change: every user's payer.
#[derive(Clone, Default)]
struct FakeEntitlements {
    payers: Arc<Mutex<HashMap<String, MacroUserIdStr<'static>>>>,
    reads: Arc<AtomicUsize>,
}

impl EntitlementSource for FakeEntitlements {
    async fn entitlement(&self, user: &MacroUserIdStr<'_>) -> Result<Entitlement> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let payer = self.payers.lock().unwrap()[&user.to_string()].clone();
        let member = user.clone().into_owned();
        if payer == member {
            // The team's owner pays for its two seats; anyone else alone.
            if member.as_ref().contains(".team@") {
                let seat =
                    MacroUserIdStr::try_from("macro|member.team@example.com".to_string()).unwrap();
                return Ok(Entitlement {
                    seat_tiers: vec![PlanTier::Premium; 2],
                    billed_users: vec![payer.clone(), seat],
                    scope: PayerScope::TeamOwner {
                        team_id: Uuid::nil(),
                    },
                    ..Entitlement::personal(payer, PlanTier::Premium)
                });
            }
            return Ok(Entitlement::personal(payer, PlanTier::Premium));
        }
        Ok(Entitlement {
            tier: PlanTier::Premium,
            seat_tiers: vec![PlanTier::Premium; 2],
            unlimited: false,
            billed_users: vec![payer.clone(), member],
            scope: PayerScope::TeamMember {
                team_id: Uuid::nil(),
            },
            payer,
        })
    }

    async fn stripe_customer_id(&self, _user: &MacroUserIdStr<'_>) -> Result<Option<String>> {
        Ok(None)
    }

    async fn team_payer(&self, _team_id: Uuid) -> Result<Option<MacroUserIdStr<'static>>> {
        Ok(None)
    }
}

/// A team (`owner` pays, `member` is billed to it) and an unrelated
/// account, each with its first position.
struct World {
    service: AiUsageRealtimeService<FakeSnapshots, FakeEntitlements>,
    snapshots: FakeSnapshots,
    entitlements: FakeEntitlements,
    owner: MacroUserIdStr<'static>,
    member: MacroUserIdStr<'static>,
    outsider: MacroUserIdStr<'static>,
}

fn world() -> World {
    let owner = user("owner.team@example.com");
    let member = user("member.team@example.com");
    let outsider = user("outsider@example.com");
    let snapshots = FakeSnapshots::default();
    snapshots.set(position(&owner, &owner, 2, 100, 1_900), &owner);
    snapshots.set(position(&member, &owner, 2, 300, 1_700), &member);
    snapshots.set(position(&outsider, &outsider, 1, 50, 1_950), &outsider);
    let entitlements = FakeEntitlements::default();
    for (who, payer) in [(&owner, &owner), (&member, &owner), (&outsider, &outsider)] {
        entitlements
            .payers
            .lock()
            .unwrap()
            .insert(who.to_string(), payer.clone());
    }
    World {
        service: AiUsageRealtimeService::new(snapshots.clone(), entitlements.clone()),
        snapshots,
        entitlements,
        owner,
        member,
        outsider,
    }
}

/// Lets `stream` learn who pays for its user (pushing nothing).
async fn settle_in(stream: &mut AiUsageStream) {
    assert!(
        tokio::time::timeout(Duration::from_secs(5), stream.next())
            .await
            .is_err(),
        "a subscription pushes nothing until its position changes"
    );
}

/// The next push within a minute, or `None`.
async fn next_push(stream: &mut AiUsageStream) -> Option<AiUsagePush> {
    tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .ok()
        .flatten()
}

#[tokio::test(start_paused = true)]
async fn a_teammates_spending_reaches_every_member_with_their_own_numbers() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    let mut member = w.service.subscribe(w.member.clone());
    let mut outsider = w.service.subscribe(w.outsider.clone());
    settle_in(&mut owner).await;
    settle_in(&mut member).await;
    settle_in(&mut outsider).await;
    let resolved = w.entitlements.reads.load(Ordering::SeqCst);

    // The member spends past their allowance: the shared headroom shrinks
    // for both seats, each keeping its own usage.
    w.snapshots
        .set(position(&w.member, &w.owner, 2, 2_600, 0), &w.member);
    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 100, 1_000), &w.owner);
    let woken = w
        .service
        .route(&UsageChange::Seat(w.member.clone()), &tracing::Span::none())
        .await;
    assert_eq!(woken, 2);

    let pushed = next_push(&mut owner).await.expect("the owner hears of it");
    assert_eq!(pushed.snapshot.payer, w.owner);
    assert_eq!(pushed.snapshot.used_cents, 100);
    assert_eq!(pushed.snapshot.remaining_cents, 1_000);
    let pushed = next_push(&mut member)
        .await
        .expect("the member hears of it");
    assert_eq!(pushed.snapshot.used_cents, 2_600);
    assert_eq!(pushed.snapshot.remaining_cents, 0);

    // Another account is never woken and never pushed.
    assert!(next_push(&mut outsider).await.is_none());
    // The member's payer was known from their own subscription.
    assert_eq!(w.entitlements.reads.load(Ordering::SeqCst), resolved);
}

#[tokio::test(start_paused = true)]
async fn a_spender_with_no_subscription_still_reaches_their_teammates() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    let mut outsider = w.service.subscribe(w.outsider.clone());
    settle_in(&mut owner).await;
    settle_in(&mut outsider).await;
    let resolved = w.entitlements.reads.load(Ordering::SeqCst);

    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 100, 400), &w.owner);
    assert_eq!(
        w.service
            .route(&UsageChange::Seat(w.member.clone()), &tracing::Span::none())
            .await,
        1
    );
    assert_eq!(
        next_push(&mut owner)
            .await
            .unwrap()
            .snapshot
            .remaining_cents,
        400
    );
    assert!(next_push(&mut outsider).await.is_none());
    assert_eq!(w.entitlements.reads.load(Ordering::SeqCst), resolved + 1);

    // The payer stays resolved for the next change.
    w.service
        .route(&UsageChange::Seat(w.member.clone()), &tracing::Span::none())
        .await;
    assert_eq!(w.entitlements.reads.load(Ordering::SeqCst), resolved + 1);
}

#[tokio::test(start_paused = true)]
async fn a_personal_accounts_spending_reads_no_payer() {
    let w = world();
    let mut outsider = w.service.subscribe(w.outsider.clone());
    settle_in(&mut outsider).await;
    let resolved = w.entitlements.reads.load(Ordering::SeqCst);
    // No local subscriber shares an account, so nobody else can move.
    assert_eq!(
        w.service
            .route(
                &UsageChange::Seat(user("stranger@example.com")),
                &tracing::Span::none()
            )
            .await,
        0
    );
    assert_eq!(w.entitlements.reads.load(Ordering::SeqCst), resolved);
}

#[tokio::test(start_paused = true)]
async fn a_payers_change_reaches_its_seats_only() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    let mut member = w.service.subscribe(w.member.clone());
    let mut outsider = w.service.subscribe(w.outsider.clone());
    settle_in(&mut owner).await;
    settle_in(&mut member).await;
    settle_in(&mut outsider).await;

    // A credit purchase lands for the team.
    let mut bought = position(&w.member, &w.owner, 2, 300, 4_000);
    bought.credit_balance_cents = 2_500;
    w.snapshots.set(bought, &w.member);
    let mut bought = position(&w.owner, &w.owner, 2, 100, 4_200);
    bought.credit_balance_cents = 2_500;
    w.snapshots.set(bought, &w.owner);
    assert_eq!(
        w.service
            .route(&UsageChange::Payer(w.owner.clone()), &tracing::Span::none())
            .await,
        2
    );
    assert_eq!(
        next_push(&mut member)
            .await
            .unwrap()
            .snapshot
            .credit_balance_cents,
        2_500
    );
    assert_eq!(
        next_push(&mut owner)
            .await
            .unwrap()
            .snapshot
            .credit_balance_cents,
        2_500
    );
    assert!(next_push(&mut outsider).await.is_none());
}

#[tokio::test(start_paused = true)]
async fn an_unchanged_position_pushes_nothing() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    // The first change has nothing to compare with: it pushes.
    let change = UsageChange::Payer(w.owner.clone());
    w.service.route(&change, &tracing::Span::none()).await;
    assert!(next_push(&mut owner).await.is_some());
    // The next one reads the same position again and pushes nothing.
    w.service.route(&change, &tracing::Span::none()).await;
    assert!(next_push(&mut owner).await.is_none());
    assert_eq!(w.snapshots.reads(&w.owner), 2);
}

#[tokio::test(start_paused = true)]
async fn a_new_subscription_reads_its_position_later_and_pushes_nothing() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    assert_eq!(w.entitlements.reads.load(Ordering::SeqCst), 1);
    // Within the spread, the subscription reads its position once, to learn
    // when its period ends; the client read its own when it subscribed.
    assert!(
        tokio::time::timeout(FIRST_READ_SPREAD, owner.next())
            .await
            .is_err()
    );
    assert_eq!(w.snapshots.reads(&w.owner), 1);
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_reads_once_per_gap() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    let reads = w.snapshots.reads(&w.owner);
    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 900, 1_100), &w.owner);
    for _ in 0..20 {
        w.service
            .route(&UsageChange::Seat(w.owner.clone()), &tracing::Span::none())
            .await;
    }
    assert_eq!(
        next_push(&mut owner).await.unwrap().snapshot.used_cents,
        900
    );
    assert_eq!(w.snapshots.reads(&w.owner), reads + 1);
}

#[tokio::test(start_paused = true)]
async fn the_period_reset_pushes_without_any_write() {
    let w = world();
    let mut ending = position(&w.owner, &w.owner, 2, 1_800, 200);
    ending.period_end = Utc::now() + chrono::TimeDelta::minutes(10);
    w.snapshots.set(ending.clone(), &w.owner);
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    // The subscription has read the ending period's position.
    w.service
        .route(&UsageChange::Payer(w.owner.clone()), &tracing::Span::none())
        .await;
    assert_eq!(
        next_push(&mut owner).await.unwrap().snapshot.used_cents,
        1_800
    );

    let mut fresh = position(&w.owner, &w.owner, 2, 0, 2_000);
    fresh.period_start = ending.period_end;
    fresh.period_end = ending.period_end + chrono::TimeDelta::days(30);
    w.snapshots.set(fresh, &w.owner);

    // Nothing is announced; the subscription wakes at its period's end,
    // within a minute after it.
    let pushed = tokio::time::timeout(Duration::from_secs(12 * 60), owner.next())
        .await
        .expect("a push at the reset")
        .unwrap();
    assert_eq!(pushed.snapshot.used_cents, 0);
    assert_eq!(pushed.snapshot.period_start, ending.period_end);
}

#[tokio::test(start_paused = true)]
async fn a_dropped_subscription_leaves_routing() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    drop(owner);
    assert_eq!(
        w.service
            .route(&UsageChange::Payer(w.owner.clone()), &tracing::Span::none())
            .await,
        0
    );
}

/// Hands the service the changes a test sends.
struct ChannelSource(tokio::sync::mpsc::UnboundedReceiver<ReceivedUsageChange>);

impl UsageChangeSource for ChannelSource {
    async fn recv(&mut self) -> std::result::Result<ReceivedUsageChange, Report> {
        self.0
            .recv()
            .await
            .ok_or_else(|| rootcause::report!("closed"))
    }
}

#[tokio::test(start_paused = true)]
async fn the_listener_routes_changes_and_a_missed_stretch_wakes_everyone() {
    let w = world();
    let (send, receive) = tokio::sync::mpsc::unbounded_channel();
    let service = w.service.clone();
    let running = tokio::spawn(async move { service.run(ChannelSource(receive)).await });
    let mut owner = w.service.subscribe(w.owner.clone());
    let mut outsider = w.service.subscribe(w.outsider.clone());
    settle_in(&mut owner).await;
    settle_in(&mut outsider).await;

    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 700, 1_300), &w.owner);
    send.send(ReceivedUsageChange::Changed {
        change: UsageChange::Seat(w.member.clone()),
        span: tracing::Span::none(),
    })
    .unwrap();
    assert_eq!(
        next_push(&mut owner).await.unwrap().snapshot.used_cents,
        700
    );
    assert!(next_push(&mut outsider).await.is_none());

    // The listener lost its connection: whatever was announced meanwhile is
    // unknown, so everyone reads again.
    w.snapshots.set(
        position(&w.outsider, &w.outsider, 1, 80, 1_920),
        &w.outsider,
    );
    send.send(ReceivedUsageChange::Missed).unwrap();
    let pushed = tokio::time::timeout(MISSED_SPREAD + Duration::from_secs(2), outsider.next())
        .await
        .expect("a push within the spread")
        .unwrap();
    assert_eq!(pushed.snapshot.used_cents, 80);

    drop(send);
    assert!(running.await.unwrap().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_teammates_change_alone_waits_the_longer_gap() {
    let w = world();
    let mut owner = w.service.subscribe(w.owner.clone());
    settle_in(&mut owner).await;
    // The owner's own change reads at once.
    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 300, 1_700), &w.owner);
    w.service
        .route(&UsageChange::Seat(w.owner.clone()), &tracing::Span::none())
        .await;
    assert_eq!(
        next_push(&mut owner).await.unwrap().snapshot.used_cents,
        300
    );

    // A teammate's change waits for the teammate gap since the last read.
    w.snapshots
        .set(position(&w.owner, &w.owner, 2, 300, 900), &w.owner);
    w.service
        .route(&UsageChange::Seat(w.member.clone()), &tracing::Span::none())
        .await;
    assert!(
        tokio::time::timeout(
            TEAMMATE_RECOMPUTE_GAP - Duration::from_secs(1),
            owner.next()
        )
        .await
        .is_err()
    );
    assert_eq!(
        next_push(&mut owner)
            .await
            .unwrap()
            .snapshot
            .remaining_cents,
        900
    );
}

/// Counts reads of the seats' usage.
#[derive(Clone, Default)]
struct CountingUsage(Arc<AtomicUsize>);

impl UsageReader for CountingUsage {
    async fn usage_cost_cents_by_user(
        &self,
        _users: &[MacroUserIdStr<'static>],
        _period: BillingPeriod,
    ) -> Result<Vec<SeatUsage>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        // A query takes time: readers arriving meanwhile overlap it.
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok(Vec::new())
    }
}

#[tokio::test(start_paused = true)]
async fn seats_read_together_share_one_aggregate_until_one_of_them_changes() {
    let counting = CountingUsage::default();
    let reads = SharedUsageReads::new(counting.clone());
    let invalidator = reads.invalidator();
    let team = [
        user("owner.team@example.com"),
        user("member.team@example.com"),
    ];
    let reversed = [team[1].clone(), team[0].clone()];
    let period = BillingPeriod::calendar_month(Utc::now());

    // Two seats of the team woken together, each listing the seats in its
    // own order: one query, which both wait for.
    let (first, second) = tokio::join!(
        reads.usage_cost_cents_by_user(&team, period),
        reads.usage_cost_cents_by_user(&reversed, period),
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(counting.0.load(Ordering::SeqCst), 1);
    // A later read within the window: the same aggregate.
    reads.usage_cost_cents_by_user(&team, period).await.unwrap();
    assert_eq!(counting.0.load(Ordering::SeqCst), 1);

    // A seat's change makes it stale at once.
    tokio::time::advance(Duration::from_millis(1)).await;
    invalidator.changed(&team[1]);
    reads.usage_cost_cents_by_user(&team, period).await.unwrap();
    assert_eq!(counting.0.load(Ordering::SeqCst), 2);

    // And it ages out.
    tokio::time::advance(SHARED_USAGE_TTL).await;
    reads.usage_cost_cents_by_user(&team, period).await.unwrap();
    assert_eq!(counting.0.load(Ordering::SeqCst), 3);
}
