//! Concrete SDK type binding for the teams compatibility boundary.

pub use teams_core::*;

/// Team models with the existing SDK identifier types.
pub mod model {
    pub use teams_core::model::*;
    /// The concrete SDK binding for [`teams_core::model::PlanPrices`].
    pub type PlanPrices = teams_core::model::PlanPrices<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::SeatPrices`].
    pub type SeatPrices = teams_core::model::SeatPrices<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::ItemQuantityChange`].
    pub type ItemQuantityChange =
        teams_core::model::ItemQuantityChange<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::SubscriptionItemView`].
    pub type SubscriptionItemView =
        teams_core::model::SubscriptionItemView<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::ComputerPurchaseCredit`].
    pub type ComputerPurchaseCredit =
        teams_core::model::ComputerPurchaseCredit<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::ProratedCharge`].
    pub type ProratedCharge = teams_core::model::ProratedCharge<stripe_sdk_types::StripeSdk>;
    /// The existing concrete SDK binding for [`teams_core::model::CreateSubscriptionArgs`].
    pub type CreateSubscriptionArgs =
        teams_core::model::CreateSubscriptionArgs<stripe_sdk_types::StripeSdk>;
}
