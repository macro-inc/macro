//! The credential limit over `rate_limit`'s token bucket, shared by every
//! process through Redis.

use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use rate_limit::{RateLimitKey, TokenBucketConfig, TokenBucketPort, TokenBucketResult};

use crate::domain::error::ArtifactError;
use crate::domain::runtime_models::Admission;
use crate::domain::runtime_ports::CredentialLimiter;

/// Credentials one person's page on one artifact may get in a burst: every
/// embed of the artifact open at once, with room for reloads.
pub const CREDENTIAL_BURST: u64 = 30;

/// How often the bucket gains a credential back: a page renews about every
/// three minutes, so this is far above what pages that stay open need.
pub const CREDENTIAL_REFILL: Duration = Duration::from_secs(10);

/// Limits credentials per artifact and viewer with a token bucket.
pub struct TokenBucketCredentialLimiter<Bucket> {
    bucket: Bucket,
}

impl<Bucket> TokenBucketCredentialLimiter<Bucket> {
    /// The limit over `bucket`.
    pub fn new(bucket: Bucket) -> Self {
        Self { bucket }
    }
}

impl<Bucket: TokenBucketPort> CredentialLimiter for TokenBucketCredentialLimiter<Bucket> {
    async fn admit(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Admission, ArtifactError> {
        let key = RateLimitKey::builder(&"artifact_credential")
            .append(&document_id)
            .append(&user.as_ref())
            .finish();
        let config = TokenBucketConfig {
            capacity: CREDENTIAL_BURST,
            refill_interval: CREDENTIAL_REFILL,
        };
        match self.bucket.take(key, config).await {
            Ok(TokenBucketResult::Taken { .. }) => Ok(Admission::Admitted),
            Ok(TokenBucketResult::Empty { retry_after }) => Ok(Admission::Limited { retry_after }),
            Err(report) => Err(ArtifactError::Internal(anyhow::anyhow!(
                "credential rate limit: {report}"
            ))),
        }
    }
}
