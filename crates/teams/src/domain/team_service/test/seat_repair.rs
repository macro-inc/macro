//! Billing a paying team's unbilled members at its next invoice.

use super::*;
use crate::domain::team_service::seat_repair::{
    PlanSeats, RepairMode, SeatRepair, SkipReason, bill_unbilled_seats_at_renewal,
};

/// A paying team of an owner, three Pro members and an agent teammate whose
/// seat is included, billing `seats`.
fn paying_team(
    team_id: uuid::Uuid,
    seats: impl IntoIterator<Item = (SeatPlan, u64)>,
) -> (MockTeamRepository, MockCustomerRepository) {
    let mut members = vec![make_team_member(
        team_id,
        "macro|owner@example.com",
        TeamRole::Owner,
    )];
    members[0].plan = SeatPlan::Business;
    for user in [
        "macro|a@example.com",
        "macro|b@example.com",
        "macro|c@example.com",
    ] {
        members.push(make_team_member(team_id, user, TeamRole::Member));
    }
    members.push(make_team_member(
        team_id,
        "macro|agent@example.com",
        TeamRole::Member,
    ));
    let mut team = MockTeamRepository::new(Vec::new(), "Repair Team", Default::default())
        .with_team_members(members);
    team.seat_included_members = vec!["macro|agent@example.com".to_string()];
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    (team, MockCustomerRepository::billing(seats))
}

#[tokio::test]
async fn a_dry_run_reports_unbilled_seats_and_changes_nothing() {
    let team_id = uuid::Uuid::from_u128(9201);
    let (team, customer) = paying_team(team_id, [(SeatPlan::Business, 1)]);
    let sets = customer.set_seat_count_calls.clone();

    let repair = bill_unbilled_seats_at_renewal(&team, &customer, &team_id, RepairMode::DryRun)
        .await
        .unwrap();

    assert_eq!(
        repair,
        SeatRepair::Seats {
            subscription_id: "sub_team".parse().unwrap(),
            plans: vec![
                PlanSeats {
                    plan: SeatPlan::Premium,
                    billed: 0,
                    members: 3,
                },
                PlanSeats {
                    plan: SeatPlan::Business,
                    billed: 1,
                    members: 1,
                },
            ],
            applied: false,
        }
    );
    assert!(sets.lock().unwrap().is_empty());
}

#[tokio::test]
async fn applying_bills_each_short_plan_at_the_next_invoice() {
    let team_id = uuid::Uuid::from_u128(9202);
    let (team, customer) = paying_team(team_id, [(SeatPlan::Business, 1), (SeatPlan::Premium, 1)]);
    let sets = customer.set_seat_count_calls.clone();
    let prorations = customer.set_seat_count_prorations.clone();

    let repair = bill_unbilled_seats_at_renewal(&team, &customer, &team_id, RepairMode::Apply)
        .await
        .unwrap();

    assert!(matches!(repair, SeatRepair::Seats { applied: true, .. }));
    // Only the short plan changes, to its member count, charged at renewal.
    assert_eq!(
        *sets.lock().unwrap(),
        vec![("sub_team".to_string(), SeatPlan::Premium, 3)]
    );
    assert_eq!(
        *prorations.lock().unwrap(),
        vec![ItemProration::NoProration]
    );
}

#[tokio::test]
async fn a_team_billing_every_member_is_left_alone() {
    let team_id = uuid::Uuid::from_u128(9203);
    // One more Pro seat than members: reported, never lowered.
    let (team, customer) = paying_team(team_id, [(SeatPlan::Business, 1), (SeatPlan::Premium, 4)]);
    let sets = customer.set_seat_count_calls.clone();

    let repair = bill_unbilled_seats_at_renewal(&team, &customer, &team_id, RepairMode::Apply)
        .await
        .unwrap();

    assert!(matches!(repair, SeatRepair::Seats { applied: false, .. }));
    assert!(sets.lock().unwrap().is_empty());
}

#[tokio::test]
async fn free_lapsed_and_enterprise_teams_are_skipped() {
    let team_id = uuid::Uuid::from_u128(9204);
    let customer = MockCustomerRepository::default();

    let (mut free, _) = paying_team(team_id, []);
    free.team_subscription_id = None;
    let (mut lapsed, _) = paying_team(team_id, []);
    lapsed.team_payment_status = false;
    let (enterprise, _) = paying_team(team_id, []);
    let enterprise = enterprise.with_enterprise(true);

    for (team, reason) in [
        (free, SkipReason::NoSubscription),
        (lapsed, SkipReason::NotPaying),
        (enterprise, SkipReason::Enterprise),
    ] {
        let repair = bill_unbilled_seats_at_renewal(&team, &customer, &team_id, RepairMode::Apply)
            .await
            .unwrap();
        assert_eq!(repair, SeatRepair::Skipped { reason });
    }
    assert!(customer.set_seat_count_calls.lock().unwrap().is_empty());
}
