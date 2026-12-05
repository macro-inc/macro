//! A subscription's terms, read off the subscription itself.

use super::*;

/// Period end, interval, currency and trial of a subscription.
pub(super) fn terms_of(
    subscription: &stripe::Subscription,
) -> Result<SubscriptionTerms, CustomerError> {
    let interval = subscription
        .items
        .data
        .iter()
        .find_map(|item| item.price.as_ref()?.recurring.as_ref())
        .map(|recurring| cadence(recurring.interval))
        .ok_or(SubscriptionDataError::MissingRecurringItem)?;
    let current_period_end = chrono::DateTime::from_timestamp(subscription.current_period_end, 0)
        .ok_or(SubscriptionDataError::InvalidPeriodEnd)?;
    Ok(SubscriptionTerms {
        current_period_end,
        interval,
        currency: subscription.currency.to_string(),
        trialing: subscription.status == stripe::SubscriptionStatus::Trialing,
    })
}
