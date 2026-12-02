use super::*;
use std::str::FromStr;

fn billing() -> SubscriptionBillingFacts {
    SubscriptionBillingFacts {
        access: BillingAccess::Team(Some(TeamRole::Owner)),
        currency: "kwd".to_owned(),
        interval: BillingInterval::Month,
        items: vec![
            RecurringItem {
                kind: RecurringItemKind::Seat(SeatPlan::Premium),
                price_id: stripe::PriceId::from_str("price_premium").unwrap(),
                quantity: 3,
                unit_amount: 2500,
                name: "Seats".to_owned(),
            },
            RecurringItem {
                kind: RecurringItemKind::Other,
                price_id: stripe::PriceId::from_str("price_large_recorded").unwrap(),
                quantity: 1,
                unit_amount: 10000,
                name: "Macro computer (billed before computers were free)".to_owned(),
            },
            RecurringItem {
                kind: RecurringItemKind::Other,
                price_id: stripe::PriceId::from_str("price_unrelated").unwrap(),
                quantity: 2,
                unit_amount: 500,
                name: "Other subscription item".to_owned(),
            },
        ],
        seats: vec![
            BillingSeat {
                plan: Some(SeatPlan::Premium),
            },
            BillingSeat {
                plan: Some(SeatPlan::Premium),
            },
        ],
        next_invoice: Some(SubscriptionNextInvoice {
            date: chrono::DateTime::from_timestamp(1_800_000_000, 0),
            amount: 17321,
        }),
    }
}

#[test]
fn real_amounts_reconcile_without_inventing_prices_or_invoice_adjustments() {
    let result = billing().render().unwrap();
    assert_eq!(result.human_seats.quantity, 2);
    assert_eq!(result.human_seats.amount, 5000);
    assert_eq!(result.subscription_total, 18500);
    assert_eq!(
        result
            .line_items
            .iter()
            .map(|item| item.amount)
            .sum::<i64>(),
        result.subscription_total
    );
    assert_eq!(result.next_invoice.unwrap().amount, 17321);
    // A computer item still on the subscription is an ordinary line.
    let computer = result
        .line_items
        .iter()
        .find(|item| item.amount == 10000)
        .unwrap();
    assert_eq!(computer.kind, SubscriptionBillingLineKind::Other);
}

#[test]
fn ordinary_or_missing_team_membership_cannot_read_financial_facts() {
    for role in [Some(TeamRole::Member), None] {
        let mut facts = billing();
        facts.access = BillingAccess::Team(role);
        assert!(facts.render().is_none());
    }
    let mut facts = billing();
    facts.access = BillingAccess::Team(Some(TeamRole::Admin));
    assert!(facts.render().is_some());
}

#[test]
fn a_provider_quantity_smaller_than_known_seats_stays_unattributed() {
    let mut facts = billing();
    facts.items[0].quantity = 1;
    let result = facts.render().unwrap();
    assert_eq!(result.human_seats.quantity, 0);
    assert_eq!(result.subscription_total, 13500);
    assert!(
        result
            .line_items
            .iter()
            .any(|item| item.kind == SubscriptionBillingLineKind::Other && item.amount == 2500)
    );
}

#[test]
fn multiple_prices_for_the_same_plan_do_not_double_allocate_members() {
    let mut facts = billing();
    facts.items.push(RecurringItem {
        kind: RecurringItemKind::Seat(SeatPlan::Premium),
        price_id: stripe::PriceId::from_str("price_premium").unwrap(),
        quantity: 2,
        unit_amount: 2750,
        name: "Another seat item".to_owned(),
    });
    let result = facts.render().unwrap();
    assert_eq!(result.human_seats.quantity, 0);
    assert_eq!(result.subscription_total, 24000);
    assert_eq!(
        result
            .line_items
            .iter()
            .map(|item| item.amount)
            .sum::<i64>(),
        result.subscription_total
    );
}

#[test]
fn quantities_that_overflow_wire_amounts_are_unavailable() {
    let mut facts = billing();
    facts.items[0].quantity = u64::MAX;
    assert!(facts.render().is_none());
}
