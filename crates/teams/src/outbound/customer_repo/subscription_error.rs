//! Typed failures for subscription data.
use crate::domain::model::CustomerError;

#[derive(Debug, thiserror::Error)]
pub(super) enum SubscriptionDataError {
    #[error("subscription has no recurring item")]
    MissingRecurringItem,
    #[error("invalid subscription period end")]
    InvalidPeriodEnd,
}

impl From<SubscriptionDataError> for CustomerError {
    fn from(error: SubscriptionDataError) -> Self {
        Self::StorageLayerError(error.into())
    }
}
