//! Billing allocation and access policy over provider and owning-domain facts.
use super::billing::{
    BillingInterval, SubscriptionBilling, SubscriptionBillingLineItem, SubscriptionBillingLineKind,
    SubscriptionNextInvoice, SubscriptionSeatTotal,
};
use {teams_core::model::SeatPlan, teams_core::model::TeamRole};
use teams_outbound::sdk::SeatPrices;

#[derive(Clone)]
pub enum BillingAccess {
    Personal,
    Team(Option<TeamRole>),
}

impl BillingAccess {
    pub fn can_view(&self) -> bool {
        matches!(
            self,
            Self::Personal | Self::Team(Some(TeamRole::Owner | TeamRole::Admin))
        )
    }
}

#[derive(Clone)]
pub struct SubscriptionBillingFacts {
    pub access: BillingAccess,
    pub currency: String,
    pub interval: BillingInterval,
    pub items: Vec<RecurringItem>,
    pub seats: Vec<BillingSeat>,
    pub next_invoice: Option<SubscriptionNextInvoice>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecurringItemKind {
    Seat(SeatPlan),
    Other,
}

#[derive(Clone)]
pub struct RecurringItem {
    pub kind: RecurringItemKind,
    pub price_id: stripe::PriceId,
    pub quantity: u64,
    pub unit_amount: i64,
    pub name: String,
}

#[derive(Clone)]
pub struct BillingSeat {
    pub plan: Option<SeatPlan>,
}

impl RecurringItemKind {
    /// A seat plan's price is a seat; anything else is other.
    pub fn for_provider_price(seats: &SeatPrices, price_id: &stripe::PriceId) -> Self {
        if let Some(plan) = seats.plan_for_price(price_id.as_str()) {
            return Self::Seat(plan);
        }
        Self::Other
    }
}

impl SubscriptionBillingFacts {
    /// Allocate actual billed quantities; unmatched or ambiguous quantities stay other.
    pub fn render(self) -> Option<SubscriptionBilling> {
        if !self.access.can_view() {
            return None;
        }
        let mut result = SubscriptionBilling {
            currency: self.currency,
            interval: self.interval,
            human_seats: SubscriptionSeatTotal::default(),
            line_items: Vec::new(),
            subscription_total: 0,
            next_invoice: self.next_invoice,
        };
        let items = self.items;
        for item in &items {
            let amount = item
                .unit_amount
                .checked_mul(i64::try_from(item.quantity).ok()?)?;
            result.subscription_total = result.subscription_total.checked_add(amount)?;
            let mut remaining = item.quantity;
            match &item.kind {
                RecurringItemKind::Seat(plan) => {
                    let seats: Vec<_> = self
                        .seats
                        .iter()
                        .filter(|seat| seat.plan.is_none_or(|seat_plan| seat_plan == *plan))
                        .collect();
                    let matching_items = items.iter().filter(|other| matches!(other.kind, RecurringItemKind::Seat(other_plan) if other_plan == *plan)).count();
                    let personal_items = items
                        .iter()
                        .filter(|other| matches!(other.kind, RecurringItemKind::Seat(_)))
                        .count();
                    if matching_items == 1
                        && (!matches!(self.access, BillingAccess::Personal) || personal_items == 1)
                        && u64::try_from(seats.len()).ok()? <= remaining
                    {
                        let quantity = u64::try_from(seats.len()).ok()?;
                        if quantity > 0 {
                            let amount = item
                                .unit_amount
                                .checked_mul(i64::try_from(quantity).ok()?)?;
                            let total = &mut result.human_seats;
                            total.quantity = total.quantity.checked_add(quantity)?;
                            total.amount = total.amount.checked_add(amount)?;
                            result.line_items.push(SubscriptionBillingLineItem {
                                kind: SubscriptionBillingLineKind::HumanSeat,
                                plan: Some(*plan),
                                quantity,
                                unit_amount: Some(item.unit_amount),
                                amount,
                                name: "Human seats".to_owned(),
                            });
                            remaining -= quantity;
                        }
                    }
                }
                RecurringItemKind::Other => {}
            }
            if remaining > 0 {
                result.line_items.push(SubscriptionBillingLineItem {
                    kind: SubscriptionBillingLineKind::Other,
                    plan: None,
                    quantity: remaining,
                    unit_amount: Some(item.unit_amount),
                    amount: item
                        .unit_amount
                        .checked_mul(i64::try_from(remaining).ok()?)?,
                    name: item.name.clone(),
                });
            }
        }
        Some(result)
    }
}

#[cfg(test)]
mod test;
