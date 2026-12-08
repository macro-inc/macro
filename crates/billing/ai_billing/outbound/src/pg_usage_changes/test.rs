//! The whole path over a real database: a counted row or a billing change
//! announced on the channel, the listener, routing, and each subscriber's
//! own recomputed position.

use super::*;
use crate::{NoOpPaymentGateway, PgBillingRepo, PgUsageReader, RolesTeamsEntitlementSource};
use ai_billing_core::BillingServiceImpl;
use ai_billing_core::realtime::{
    AiUsageRealtimeService, AiUsageStream, AiUsageSubscriptionService,
};
use ai_usage_core::{AiFeature, AiUsageEnforcement, UsageContext};
use futures::StreamExt as _;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl;
use roles_and_permissions_outbound::pgpool::MacroDB;
use std::time::Duration;
use teams_outbound::team_repo::TeamRepositoryImpl;

/// Long enough for a local read; a push that should come comes well within it.
const PUSH_WAIT: Duration = Duration::from_secs(10);
/// How long a subscription is given to read its first position.
const FIRST_READ: Duration = Duration::from_secs(2);

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

fn entitlements(
    pool: &PgPool,
) -> RolesTeamsEntitlementSource<UserRolesAndPermissionsServiceImpl<MacroDB>, TeamRepositoryImpl> {
    RolesTeamsEntitlementSource::new(
        UserRolesAndPermissionsServiceImpl::new(MacroDB::new(pool.clone())),
        TeamRepositoryImpl::new(pool.clone()),
    )
}

/// The live usage service a DSS task runs, listening on `pool`.
async fn live_usage(pool: &PgPool) -> impl AiUsageSubscriptionService + Clone {
    let service = AiUsageRealtimeService::new(
        BillingServiceImpl::new(
            entitlements(pool),
            PgUsageReader::new(pool.clone()),
            PgBillingRepo::new(pool.clone(), crate::pricing_fixture::pricing()),
            NoOpPaymentGateway,
            crate::pricing_fixture::pricing(),
        )
        .with_enforcement(AiUsageEnforcement::Enabled),
        entitlements(pool),
    );
    let listener = PgUsageChangeListener::connect(pool).await.unwrap();
    let running = service.clone();
    tokio::spawn(async move { running.run(listener).await });
    service
}

async fn first_read(stream: &mut AiUsageStream) {
    assert!(
        tokio::time::timeout(FIRST_READ, stream.next())
            .await
            .is_err(),
        "nothing is pushed before the position changes"
    );
}

/// `user` makes a counted model call: 6M input tokens of a $5/M model, $30
/// at cost, past Premium's $20 test allowance.
fn spend(pool: &PgPool, spender: &MacroUserIdStr<'static>) {
    ai_usage_outbound::composition::pg_recorder_with_enforcement(
        pool.clone(),
        AiUsageEnforcement::Enabled,
    )
    .record(
        UsageContext::new(AiFeature::Chat, spender.clone()).into_event(
            "claude-opus-5".into(),
            ai_usage_core::UsageAmount::Tokens {
                input: 6_000_000,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            },
        ),
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../accounts/teams/outbound/fixtures",
        scripts("entitlement_teams")
    )
)]
async fn a_teammates_counted_call_reaches_the_other_member_with_their_own_numbers(pool: PgPool) {
    let service = live_usage(&pool).await;
    let owner = user("paid-owner@example.com");
    let member = user("paid-member@example.com");
    // A member of another team, on an account of their own.
    let other = user("canceled-member@example.com");
    let mut owner_pushes = service.subscribe(owner.clone());
    let mut member_pushes = service.subscribe(member.clone());
    let mut other_pushes = service.subscribe(other.clone());
    first_read(&mut owner_pushes).await;
    first_read(&mut member_pushes).await;
    first_read(&mut other_pushes).await;

    spend(&pool, &member);

    let pushed = tokio::time::timeout(PUSH_WAIT, owner_pushes.next())
        .await
        .expect("the owner hears of the member's spending")
        .unwrap();
    // The owner's own seat, and the team's shared overrun.
    assert_eq!(pushed.snapshot.payer, owner);
    assert_eq!(pushed.snapshot.seats, 2);
    assert_eq!(pushed.snapshot.used_cents, 0);
    assert!(pushed.snapshot.uncovered_cents > 0);

    let pushed = tokio::time::timeout(PUSH_WAIT, member_pushes.next())
        .await
        .expect("the member hears of their own spending")
        .unwrap();
    assert_eq!(pushed.snapshot.payer, owner);
    assert_eq!(pushed.snapshot.used_cents, 3_000);
    assert_eq!(pushed.snapshot.remaining_cents, 0);

    // The other account's position never moved and nothing reached it.
    assert!(
        tokio::time::timeout(FIRST_READ, other_pushes.next())
            .await
            .is_err()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../accounts/teams/outbound/fixtures",
        scripts("entitlement_teams")
    )
)]
async fn a_credit_purchase_reaches_every_seat_of_its_payer(pool: PgPool) {
    let service = live_usage(&pool).await;
    let owner = user("paid-owner@example.com");
    let member = user("paid-member@example.com");
    let mut member_pushes = service.subscribe(member.clone());
    first_read(&mut member_pushes).await;

    // The checkout webhook books a purchase in the authentication service.
    let billing = BillingServiceImpl::new(
        entitlements(&pool),
        PgUsageReader::new(pool.clone()),
        PgBillingRepo::new(pool.clone(), crate::pricing_fixture::pricing()),
        NoOpPaymentGateway,
        crate::pricing_fixture::pricing(),
    )
    .with_change_publisher(std::sync::Arc::new(PgUsageChangePublisher::new(
        pool.clone(),
    )));
    ai_billing_core::BillingService::apply_credit_purchase(&billing, &owner, 2_500, "cs_live")
        .await
        .unwrap();

    let pushed = tokio::time::timeout(PUSH_WAIT, member_pushes.next())
        .await
        .expect("the member hears of the team's purchase")
        .unwrap();
    assert_eq!(pushed.snapshot.credit_balance_cents, 2_500);
    assert_eq!(pushed.snapshot.used_cents, 0);
}
