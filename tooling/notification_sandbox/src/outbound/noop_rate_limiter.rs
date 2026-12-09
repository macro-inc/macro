//! Rate limiter adapter that always allows requests in the local sandbox.

use rate_limit_core::{RateLimitCheckResult, RateLimitConfig, RateLimitKey, RateLimitPort};
use rootcause::Report;

/// Rate limit port that always allows (no-op for local sandbox).
pub(crate) struct NoOpRateLimitPort;

impl RateLimitPort for NoOpRateLimitPort {
    async fn check(
        &self,
        _key: RateLimitKey,
        _config: RateLimitConfig,
    ) -> Result<RateLimitCheckResult, Report> {
        Ok(Ok(0))
    }

    async fn decrement(&self, _key: &RateLimitKey) -> Result<(), Report> {
        Ok(())
    }
}
