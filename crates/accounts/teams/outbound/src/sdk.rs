//! The teams core bound to the `async-stripe` SDK: the types and service the
//! production composition uses.

use stripe_sdk_types::StripeSdk;

/// [`teams_core::model::PlanPrices`] over the SDK's ids.
pub type PlanPrices = teams_core::model::PlanPrices<StripeSdk>;
/// [`teams_core::model::SeatPrices`] over the SDK's ids.
pub type SeatPrices = teams_core::model::SeatPrices<StripeSdk>;
/// [`teams_core::model::ItemQuantityChange`] over the SDK's ids.
pub type ItemQuantityChange = teams_core::model::ItemQuantityChange<StripeSdk>;
/// [`teams_core::model::SubscriptionItemView`] over the SDK's ids.
pub type SubscriptionItemView = teams_core::model::SubscriptionItemView<StripeSdk>;
/// [`teams_core::model::ComputerPurchaseCredit`] over the SDK's ids.
pub type ComputerPurchaseCredit = teams_core::model::ComputerPurchaseCredit<StripeSdk>;
/// [`teams_core::model::ProratedCharge`] over the SDK's ids.
pub type ProratedCharge = teams_core::model::ProratedCharge<StripeSdk>;
/// [`teams_core::model::CreateSubscriptionArgs`] over the SDK's ids.
pub type CreateSubscriptionArgs = teams_core::model::CreateSubscriptionArgs<StripeSdk>;

/// [`teams_core::team_service::TeamServiceImpl`] over the SDK, with the
/// service's usual argument order and the no-op defaults.
pub type TeamServiceImpl<
    TR,
    CR,
    CS,
    URPS,
    NI,
    CE,
    TCRMS,
    TA = teams_core::team_analytics::NoOpTeamAnalytics,
    CNE = teams_core::contacts_enqueuer::NoOpContactsEnqueuer,
    EB = macro_event_broker_core::NoopMacroEventBroker,
    OSR = teams_core::open_seat_release::NoOpOpenSeatRelease,
    OEC = teams_core::owned_entity_cleanup::UnwiredOwnedEntityCleanup,
> = teams_core::team_service::TeamServiceImpl<
    StripeSdk,
    TR,
    CR,
    CS,
    URPS,
    NI,
    CE,
    TCRMS,
    TA,
    CNE,
    EB,
    OSR,
    OEC,
>;
