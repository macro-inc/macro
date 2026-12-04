//! The usage breakdown read: the same position and metered usage the summary
//! shows, split by what the usage went to.

use super::{BillingServiceImpl, Position};
use crate::domain::models::Result;
use crate::domain::ports::{BillingRepo, EntitlementSource, PaymentGateway, UsageReader};
use crate::domain::usage_breakdown::{BreakdownPeriod, UsageBreakdown, usage_breakdown};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

/// Sources listed per category.
const TOP_SOURCES: u8 = 10;

impl<E, U, R, P> BillingServiceImpl<E, U, R, P>
where
    E: EntitlementSource,
    U: UsageReader,
    R: BillingRepo,
    P: PaymentGateway,
{
    /// Break down `user`'s usage in the period containing `now`, or the one
    /// before it. The snapshot of that period supplies the usage bar's metered
    /// usage and limit, so the categories add up to the bar.
    pub(super) async fn breakdown(
        &self,
        user: &MacroUserIdStr<'_>,
        period: BreakdownPeriod,
        now: DateTime<Utc>,
    ) -> Result<UsageBreakdown> {
        let Position {
            entitlement,
            settings,
            period: current,
        } = self.position(user, now).await?;
        let window = match period {
            BreakdownPeriod::Current => current,
            BreakdownPeriod::Previous => current.previous(),
        };
        let position = Position {
            entitlement,
            settings,
            period: window,
        };
        let snapshot = self.snapshot_at(user, &position).await?;
        let costs = self
            .usage
            .usage_cost_by_category(user, window, TOP_SOURCES)
            .await?;
        let included_cents = (!snapshot.unlimited).then_some(snapshot.included_cents);
        Ok(usage_breakdown(
            period,
            window,
            costs,
            snapshot.used_cents,
            included_cents,
        ))
    }
}
