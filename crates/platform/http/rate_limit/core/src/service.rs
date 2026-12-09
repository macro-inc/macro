use rootcause::Report;

use crate::models::RateLimitConfig;
use crate::models::RateLimitKey;
use crate::models::RateLimitResult;
use crate::ports::RateLimitPort;
use crate::{models::RateLimitOk, ports::RateLimitService};

#[cfg(test)]
mod test;

/// a concrete struct which implements [RateLimitService]
#[derive(Clone)]
pub struct RateLimitServiceImpl<R> {
    /// the inner impl of [RateLimitPort]
    pub repo: R,
}

impl<R> RateLimitService for RateLimitServiceImpl<R>
where
    R: RateLimitPort,
{
    async fn check_rate_limit(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitResult, Report> {
        let result = self.repo.check(key.clone(), config.clone()).await?;
        Ok(result.map(|current_count| RateLimitOk {
            current_count,
            key,
            config,
        }))
    }

    #[tracing::instrument(err, skip(self))]
    async fn rollback_ticket(&self, ticket: RateLimitOk) -> Result<(), Report> {
        self.repo.decrement(&ticket.key).await
    }
}
