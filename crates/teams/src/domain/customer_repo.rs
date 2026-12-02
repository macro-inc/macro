//! Contains the domain logic for teams handling the customers

use std::collections::{BTreeMap, HashMap};

use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::model::{
    ComputerPurchaseCredit, CustomerError, ItemChangeSettlement, ItemChangeStatus, ItemProration,
    ItemQuantityChange, ItemRemoval, PaymentTerms, PriceInfo, ProratedCharge, ScheduledSeatPlan,
    SeatDowngrade, SeatPlan, SubscriptionItemView, SubscriptionTerms,
};

/// The CustomerRepository defines a set of actions to perform on customer data
///
/// A team subscription carries one seat item per [`SeatPlan`] in use, each
/// with `quantity` = the members on that plan. Implementations add the item
/// when the first seat on a plan appears and drop it when the last one goes.
pub trait CustomerRepository: Clone + Send + Sync + 'static {
    /// Keeps one team's billing reconciliation and seat changes serialized across replicas.
    /// Dropping the guard releases the lock, including on errors or cancellation.
    type TeamBillingGuard: Send;

    /// Acquire before reading or changing effective membership plans or renewal facts.
    fn lock_team_billing(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Self::TeamBillingGuard, CustomerError>> + Send;

    /// Read only this user's plan from an attached, Macro-owned schedule.
    fn scheduled_seat_plan(
        &self,
        subscription: &stripe::SubscriptionId,
        schedule: &stripe::SubscriptionScheduleId,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ScheduledSeatPlan>, CustomerError>> + Send;

    /// Read this member's pending change from the subscription's attached schedule.
    /// Already applied phases do not count as pending changes.
    fn pending_seat_plan(
        &self,
        subscription: &stripe::SubscriptionId,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ScheduledSeatPlan>, CustomerError>> + Send;

    /// Read all pending seat changes from the attached, Macro-owned schedule.
    /// Already applied phases do not count as pending changes.
    fn pending_seat_plans(
        &self,
        subscription: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<HashMap<String, ScheduledSeatPlan>, CustomerError>> + Send;

    /// Mark subscription as a team subscription
    fn convert_subscription_to_team(
        &self,
        subscription_id: &stripe::SubscriptionId,
        team_id: &uuid::Uuid,
        team_owner_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// The customer's active subscription, or their trialing one when none is
    /// active. `None` when they have neither.
    fn get_subscription_id_for_customer(
        &self,
        customer_id: &stripe::CustomerId,
    ) -> impl Future<Output = Result<Option<stripe::SubscriptionId>, CustomerError>> + Send;

    /// Add `amount` seats on `plan` to a subscription.
    fn increment_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Remove `amount` seats on `plan` from a subscription.
    ///
    /// Implementations must not let the subscription's total seat count
    /// drop below one.
    fn decrement_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// How many seats the subscription bills on each plan. Plans with no
    /// seat item are absent.
    fn seat_counts(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<BTreeMap<SeatPlan, u64>, CustomerError>> + Send;

    /// Bill exactly `quantity` seats on `plan`, adding the plan's seat item
    /// when it has none. `proration` says how the change bills the period
    /// already under way: [`ItemProration::InvoiceNow`] charges the rest of
    /// it at once, [`ItemProration::NoProration`] leaves the new count to the
    /// next invoice. Setting a count the subscription already bills sends
    /// nothing, so a retry is safe.
    fn set_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        quantity: u64,
        proration: ItemProration,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Move one seat from `from` to `to`, invoicing the proration at once.
    /// Both items change in a single update so the customer sees one
    /// adjustment.
    fn move_seat(
        &self,
        subscription_id: &stripe::SubscriptionId,
        from: SeatPlan,
        to: SeatPlan,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Schedule a seat downgrade at renewal, or cancel that seat's pending change.
    /// Current prices and entitlements remain unchanged.
    fn schedule_seat_plan(
        &self,
        subscription: &stripe::SubscriptionId,
        user: &MacroUserIdStr<'_>,
        downgrade: Option<SeatDowngrade>,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Cancel any pending downgrade and replace the personal price atomically with
    /// respect to other provider mutations, invoicing proration immediately.
    ///
    /// When `end_trial` is set, end an in-progress trial and start the new plan's
    /// billing cycle now. An upgrade above Premium sets this while the subscription is still
    /// trialing so the trial cannot move onto a pricier plan.
    fn upgrade_personal_plan(
        &self,
        subscription: &stripe::SubscriptionId,
        plan: SeatPlan,
        end_trial: bool,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Member plans whose scheduled phase has actually started at the provider.
    fn renewed_seat_plans(
        &self,
        subscription: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<Vec<(String, SeatPlan)>, CustomerError>> + Send;

    /// Acknowledge successfully applied renewal changes; retries remain safe.
    fn acknowledge_renewed_seat_plans(
        &self,
        subscription: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Replay an internally generated operation key before resolving current
    /// subscription/prices. Returns false only if no charge was attempted.
    fn replay_item_change(
        &self,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<bool, CustomerError>> + Send;

    /// Apply every change to the subscription in ONE update, billed as
    /// `proration` says (through the schedule, when one is attached, like seat
    /// changes). A declined payment fails with [`CustomerError::PaymentFailed`]
    /// and changes nothing. A change that would take a price below zero fails
    /// with [`CustomerError::QuantityBelowZero`] before anything is sent.
    /// `idempotency_key` names this one logical change: a retry with the same
    /// key after it was applied is a no-op.
    fn change_item_quantities(
        &self,
        subscription_id: &stripe::SubscriptionId,
        changes: Vec<ItemQuantityChange>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Create a price of its own for one computer, a copy of `base` (same
    /// product, amount, currency and interval) carrying `computer_id` in its
    /// metadata. A subscription cannot hold two items of one price, so each
    /// computer's item bills its own price. Idempotent by `idempotency_key`.
    fn create_computer_price(
        &self,
        base: &stripe::PriceId,
        computer_id: &str,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<stripe::PriceId, CustomerError>> + Send;

    /// Add one item of `computer_price` carrying `computer_id` in its
    /// metadata, plus `extra` quantity changes, in ONE update billed as
    /// `proration` says, like [`Self::change_item_quantities`].
    fn add_computer_item(
        &self,
        subscription_id: &stripe::SubscriptionId,
        computer_price: &stripe::PriceId,
        computer_id: &str,
        extra: Vec<ItemQuantityChange>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Remove one item without proration. An item already gone is
    /// [`ItemRemoval::AlreadyGone`].
    fn remove_subscription_item(
        &self,
        subscription_id: &stripe::SubscriptionId,
        item_id: &stripe::SubscriptionItemId,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<ItemRemoval, CustomerError>> + Send;

    /// Credit note the lines `computer_id`'s purchase added to a paid
    /// invoice of the subscription, refunding the card part. Idempotent on
    /// `idempotency_key`. `None` when no paid invoice carries the computer.
    fn refund_computer_purchase(
        &self,
        subscription_id: &stripe::SubscriptionId,
        computer_id: computer_id::ComputerId,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<Option<ComputerPurchaseCredit>, CustomerError>> + Send;

    /// Every item on the subscription, all pages.
    fn subscription_items(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<Vec<SubscriptionItemView>, CustomerError>> + Send;

    /// End an item change whose outcome stayed unknown: if it reached the
    /// subscription it is [`ItemChangeSettlement::Applied`]; otherwise its
    /// receipt is abandoned so no later replay can send it. With no receipt
    /// yet, an abandoned one is written on `fence` (under its guard), so a
    /// send still on its way can never charge later.
    fn settle_item_change(
        &self,
        idempotency_key: &str,
        fence: Option<&stripe::SubscriptionId>,
    ) -> impl Future<Output = Result<ItemChangeSettlement, CustomerError>> + Send;

    /// Where the change keyed `idempotency_key` stands; `None` when it was never sent.
    fn item_change_status(
        &self,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<Option<ItemChangeStatus>, CustomerError>> + Send;

    /// The subscription's current period end, interval and currency.
    fn subscription_terms(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<SubscriptionTerms, CustomerError>> + Send;

    /// The subscription's terms and the card it charges, from ONE read.
    fn payment_terms(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<PaymentTerms, CustomerError>> + Send;

    /// What adding one item of each of `prices` would invoice now, from ONE
    /// invoice preview that changes nothing. One charge per price, in order.
    fn preview_prorations(
        &self,
        subscription_id: &stripe::SubscriptionId,
        prices: &[stripe::PriceId],
    ) -> impl Future<Output = Result<Vec<ProratedCharge>, CustomerError>> + Send;

    /// What a price charges per unit.
    fn price(
        &self,
        price_id: &stripe::PriceId,
    ) -> impl Future<Output = Result<PriceInfo, CustomerError>> + Send;

    /// Ends every personal subscription the customer still has (one with no
    /// team metadata, not yet cancelled), because its subscriber joined a
    /// team: nobody on a team pays for a plan of their own. An active one is
    /// cancelled now with its unused time refunded to the card that paid
    /// it; a trialing one just ends. A refund that fails is logged and left
    /// on the customer's credit balance; it never fails the call, since the
    /// subscription has already ended. Returns the subscriptions it ended.
    fn end_personal_subscriptions(
        &self,
        customer_id: &stripe::CustomerId,
    ) -> impl Future<Output = Result<Vec<stripe::SubscriptionId>, CustomerError>> + Send;

    /// Cancels a subscription immediately. A subscription that is already
    /// cancelled or no longer exists counts as cancelled.
    fn cancel_subscription(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;
}
