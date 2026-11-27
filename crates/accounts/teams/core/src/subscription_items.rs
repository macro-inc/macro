//! Non-seat items (Macro computers) on a team's subscription: one item, at a
//! price of its own, per computer.

use crate::model::{
    ComputerPurchaseCredit, CustomerError, ItemChangeSettlement, ItemChangeStatus, ItemProration,
    ItemQuantityChange, ItemRemoval, PaymentTerms, PriceInfo, ProratedCharge, SubscriptionItemView,
    SubscriptionTerms, TeamError,
};

/// Errors from changing or reading a team subscription's items.
#[derive(Debug, thiserror::Error)]
pub enum TeamSubscriptionItemsError {
    /// The team has no subscription to bill items on.
    #[error("the team has no subscription")]
    NoSubscription,
    /// Reading the team failed.
    #[error(transparent)]
    Team(#[from] TeamError),
    /// The billing provider refused or failed the change.
    #[error(transparent)]
    Customer(#[from] CustomerError),
}

/// Changes and reads a team subscription's items by price. Seat items keep
/// their own accounting in [`crate::team_repo::TeamService`]; this
/// never interprets which price is a seat.
pub trait TeamSubscriptionItems<Provider: stripe_provider::StripeTypes>:
    Clone + Send + Sync + 'static
{
    /// Finish an earlier internally keyed operation using its durable receipt.
    /// Returns false only when it has not reached the billing provider yet.
    fn replay_subscription_item_change(
        &self,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<bool, TeamSubscriptionItemsError>> + Send;

    /// Apply `changes` to the team subscription in one update, serialized
    /// with the team's seat changes. See
    /// [`crate::customer_repo::CustomerRepository::change_item_quantities`].
    fn change_team_subscription_items(
        &self,
        team_id: &uuid::Uuid,
        changes: Vec<ItemQuantityChange<Provider>>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<(), TeamSubscriptionItemsError>> + Send;

    /// A price of its own for one computer, copied from `base`. See
    /// [`crate::customer_repo::CustomerRepository::create_computer_price`].
    fn create_computer_price(
        &self,
        base: &Provider::PriceId,
        computer_id: &str,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<Provider::PriceId, TeamSubscriptionItemsError>> + Send;

    /// Add one computer's own item plus `extra` changes in one update,
    /// serialized with the team's seat changes.
    fn add_team_computer_item(
        &self,
        team_id: &uuid::Uuid,
        computer_price: &Provider::PriceId,
        computer_id: &str,
        extra: Vec<ItemQuantityChange<Provider>>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<(), TeamSubscriptionItemsError>> + Send;

    /// Remove one item from the team subscription without proration.
    fn remove_team_subscription_item(
        &self,
        team_id: &uuid::Uuid,
        item_id: &Provider::SubscriptionItemId,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<ItemRemoval, TeamSubscriptionItemsError>> + Send;

    /// Undo `computer_id`'s purchase with a credit note on the invoice it
    /// paid, refunding the card part. Idempotent on `idempotency_key`.
    /// `None` when no paid invoice carries the computer.
    fn refund_computer_purchase(
        &self,
        team_id: &uuid::Uuid,
        computer_id: computer_id::ComputerId,
        idempotency_key: &str,
    ) -> impl Future<
        Output = Result<Option<ComputerPurchaseCredit<Provider>>, TeamSubscriptionItemsError>,
    > + Send;

    /// Every item on the team subscription.
    fn team_subscription_items(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<
        Output = Result<Vec<SubscriptionItemView<Provider>>, TeamSubscriptionItemsError>,
    > + Send;

    /// End an item change whose outcome stayed unknown, for good. A change
    /// never sent is fenced on the team's subscription, so it never will be.
    fn settle_subscription_item_change(
        &self,
        team_id: &uuid::Uuid,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<ItemChangeSettlement, TeamSubscriptionItemsError>> + Send;

    /// Where the change keyed `idempotency_key` stands; `None` when it was never sent.
    fn subscription_item_change_status(
        &self,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<Option<ItemChangeStatus>, TeamSubscriptionItemsError>> + Send;

    /// The team subscription's period end, interval and currency.
    fn team_subscription_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<SubscriptionTerms, TeamSubscriptionItemsError>> + Send;

    /// The team subscription's terms and the card it charges, from one read.
    fn team_payment_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<PaymentTerms, TeamSubscriptionItemsError>> + Send;

    /// What adding one item of each of `prices` to the team subscription
    /// would invoice now, from one preview that changes nothing. One charge
    /// per price, in order.
    fn preview_item_prorations(
        &self,
        team_id: &uuid::Uuid,
        prices: &[Provider::PriceId],
    ) -> impl Future<Output = Result<Vec<ProratedCharge<Provider>>, TeamSubscriptionItemsError>> + Send;

    /// What a price charges per unit.
    fn price(
        &self,
        price_id: &Provider::PriceId,
    ) -> impl Future<Output = Result<PriceInfo, TeamSubscriptionItemsError>> + Send;
}
