//! Provider interval mapping and subscription item reads.

use super::*;

pub(super) fn cadence(interval: stripe::RecurringInterval) -> BillingCadence {
    match interval {
        stripe::RecurringInterval::Day => BillingCadence::Day,
        stripe::RecurringInterval::Week => BillingCadence::Week,
        stripe::RecurringInterval::Month => BillingCadence::Month,
        stripe::RecurringInterval::Year => BillingCadence::Year,
    }
}

/// Subscription items read per page.
const ITEM_PAGE: u64 = 100;

/// Every item on a subscription, read a page at a time.
pub async fn list_subscription_items(
    client: &stripe::Client,
    subscription_id: &stripe::SubscriptionId,
) -> Result<Vec<stripe::SubscriptionItem>, stripe::StripeError> {
    let mut params = stripe::ListSubscriptionItems::new(subscription_id.clone());
    params.limit = Some(ITEM_PAGE);
    let mut items = Vec::new();
    loop {
        let page = traced(
            stripe_span!("stripe.subscription_items.list", subscription_id = %subscription_id),
            stripe::SubscriptionItem::list(client, &params),
        )
        .await?;
        if !page.has_more {
            items.extend(page.data);
            return Ok(items);
        }
        // More to read needs a cursor; an empty page has none to give.
        let Some(last) = page.data.last() else {
            return Err(stripe::StripeError::ClientError(
                "missing subscription item cursor".to_owned(),
            ));
        };
        params.starting_after = Some(last.id.clone());
        items.extend(page.data);
    }
}
