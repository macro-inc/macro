use rootcause::Report;
use {
    rate_limit_core::RateLimitCheckResult, rate_limit_core::RateLimitConfig,
    rate_limit_core::RateLimitKey, rate_limit_core::RateLimitPort,
};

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
