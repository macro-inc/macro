//! Contains the domain logic for teams handling the customers

use std::collections::{BTreeMap, HashMap};

use macro_user_id::user_id::MacroUserIdStr;

use crate::model::{
    CustomerError, ScheduledSeatPlan, SeatDowngrade, SeatPlan, SubscriptionStatus,
    SubscriptionTerms,
};

/// The CustomerRepository defines a set of actions to perform on customer data
///
/// A team subscription carries one seat item per [`SeatPlan`] in use, each
/// with `quantity` = the members on that plan. Implementations add the item
/// when the first seat on a plan appears and drop it when the last one goes.
pub trait CustomerRepository<Provider: stripe_provider::StripeTypes>:
    Clone + Send + Sync + 'static
{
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
        subscription: &Provider::SubscriptionId,
        schedule: &Provider::SubscriptionScheduleId,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ScheduledSeatPlan>, CustomerError>> + Send;

    /// Read this member's pending change from the subscription's attached schedule.
    /// Already applied phases do not count as pending changes.
    fn pending_seat_plan(
        &self,
        subscription: &Provider::SubscriptionId,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ScheduledSeatPlan>, CustomerError>> + Send;

    /// Read all pending seat changes from the attached, Macro-owned schedule.
    /// Already applied phases do not count as pending changes.
    fn pending_seat_plans(
        &self,
        subscription: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<HashMap<String, ScheduledSeatPlan>, CustomerError>> + Send;

    /// Mark subscription as a team subscription
    fn convert_subscription_to_team(
        &self,
        subscription_id: &Provider::SubscriptionId,
        team_id: &uuid::Uuid,
        team_owner_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// The customer's active subscription, or their trialing one when none is
    /// active. `None` when they have neither.
    fn get_subscription_id_for_customer(
        &self,
        customer_id: &Provider::CustomerId,
    ) -> impl Future<Output = Result<Option<Provider::SubscriptionId>, CustomerError>> + Send;

    /// Add `amount` seats on `plan` to a subscription.
    fn increment_seat_count(
        &self,
        subscription_id: &Provider::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Remove `amount` seats on `plan` from a subscription.
    ///
    /// Implementations must not let the subscription's total seat count
    /// drop below one.
    fn decrement_seat_count(
        &self,
        subscription_id: &Provider::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// How many seats the subscription bills on each plan. Plans with no
    /// seat item are absent.
    fn seat_counts(
        &self,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<BTreeMap<SeatPlan, u64>, CustomerError>> + Send;

    /// Bill exactly `quantity` seats on `plan`, invoicing any proration at
    /// once. Setting a count the subscription already bills sends nothing,
    /// so a retry is safe.
    fn set_seat_count(
        &self,
        subscription_id: &Provider::SubscriptionId,
        plan: SeatPlan,
        quantity: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Move one seat from `from` to `to`, invoicing the proration at once.
    /// Both items change in a single update so the customer sees one
    /// adjustment.
    fn move_seat(
        &self,
        subscription_id: &Provider::SubscriptionId,
        from: SeatPlan,
        to: SeatPlan,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Schedule a seat downgrade at renewal, or cancel that seat's pending change.
    /// Current prices and entitlements remain unchanged.
    fn schedule_seat_plan(
        &self,
        subscription: &Provider::SubscriptionId,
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
        subscription: &Provider::SubscriptionId,
        plan: SeatPlan,
        end_trial: bool,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// Member plans whose scheduled phase has actually started at the provider.
    fn renewed_seat_plans(
        &self,
        subscription: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<Vec<(String, SeatPlan)>, CustomerError>> + Send;

    /// Acknowledge successfully applied renewal changes; retries remain safe.
    fn acknowledge_renewed_seat_plans(
        &self,
        subscription: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;

    /// The subscription's current status at the billing provider.
    fn subscription_status(
        &self,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<SubscriptionStatus, CustomerError>> + Send;

    /// The subscription's current period end, interval and currency.
    fn subscription_terms(
        &self,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<SubscriptionTerms, CustomerError>> + Send;

    /// Ends every personal subscription the customer still has (one with no
    /// team metadata, not yet cancelled), because its subscriber joined a
    /// team: nobody on a team pays for a plan of their own. An active one is
    /// cancelled now with its unused time refunded to the card that paid
    /// it; a trialing one just ends. A refund that fails is logged and left
    /// on the customer's credit balance; it never fails the call, since the
    /// subscription has already ended. Returns the subscriptions it ended.
    fn end_personal_subscriptions(
        &self,
        customer_id: &Provider::CustomerId,
    ) -> impl Future<Output = Result<Vec<Provider::SubscriptionId>, CustomerError>> + Send;

    /// Cancels a subscription immediately. A subscription that is already
    /// cancelled or no longer exists counts as cancelled.
    fn cancel_subscription(
        &self,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send;
}
