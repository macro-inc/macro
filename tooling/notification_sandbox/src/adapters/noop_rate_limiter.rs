use rate_limit::{RateLimitCheckResult, RateLimitConfig, RateLimitKey, RateLimitPort};
use rootcause::Report;

/// Rate limit port that always allows (no-op for sandbox).
pub struct NoOpRateLimitPort;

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
