//! Where the whole-day dates rollout is decided.

#[cfg(test)]
mod test;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::ports::{WholeDayDates, WholeDayDatesOff, WholeDayDatesOn};

/// Per-user rollout key, shared with the web registry. A missing flag is off.
pub const WHOLE_DAY_DATES_FLAG: &str = "enable-whole-day-dates";

/// The rollout read from the user's feature flags; failing to load them is off.
pub struct FlaggedWholeDayDates<F>(pub F);

impl<F: FeatureFlags + 'static> WholeDayDates for FlaggedWholeDayDates<F> {
    fn enabled_for<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            match self.0.load(user).await {
                Ok(flags) => flags.is_enabled(WHOLE_DAY_DATES_FLAG),
                Err(error) => {
                    tracing::warn!(error = ?error, "failed to load the whole-day dates flag; it stays off");
                    false
                }
            }
        })
    }
}

/// The rollout a host composes: on for everyone on a local stack, each
/// user's flag elsewhere, and off on a host without a flag client.
pub fn whole_day_dates<F: FeatureFlags + 'static>(
    local: bool,
    flags: Option<F>,
) -> Arc<dyn WholeDayDates> {
    match (local, flags) {
        (true, _) => Arc::new(WholeDayDatesOn),
        (false, Some(flags)) => Arc::new(FlaggedWholeDayDates(flags)),
        (false, None) => Arc::new(WholeDayDatesOff),
    }
}
