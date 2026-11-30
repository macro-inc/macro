//! Who a sender is and what they are allowed, from the rest of Macro.

use std::time::Duration;

use async_trait::async_trait;
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitService};
use rootcause::{Report, compat::IntoRootcause};
use sqlx::PgPool;

use crate::domain::ports::{Accounts, Sender};

/// Per-user rollout key, shared with the web app's flag registry.
pub const CONTRACTS_FLAG: &str = "enable-contracts";
/// Messages one sender's packets may send to other people in a day.
const DAILY_MAIL: u64 = 500;
/// The window the allowance is counted over.
const MAIL_WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether Contracts is on for a user.
#[derive(Debug, Clone)]
pub enum Rollout<Flags> {
    /// On for everyone, as a local stack runs it.
    Everyone,
    /// On for users the flag is on for.
    Flagged(Flags),
}

/// Accounts over MacroDB, the feature flags, and the shared rate limiter.
pub struct MacroAccounts<Flags, Limiter> {
    pool: PgPool,
    rollout: Rollout<Flags>,
    limiter: Limiter,
}

impl<Flags, Limiter> MacroAccounts<Flags, Limiter> {
    /// Accounts over these adapters.
    pub fn new(pool: PgPool, rollout: Rollout<Flags>, limiter: Limiter) -> Self {
        Self {
            pool,
            rollout,
            limiter,
        }
    }
}

#[async_trait]
impl<Flags, Limiter> Accounts for MacroAccounts<Flags, Limiter>
where
    Flags: FeatureFlags + 'static,
    Limiter: RateLimitService,
{
    #[tracing::instrument(name = "contracts.accounts.enabled", skip_all)]
    async fn enabled(&self, user: &str) -> bool {
        let flags = match &self.rollout {
            Rollout::Everyone => return true,
            Rollout::Flagged(flags) => flags,
        };
        let Ok(user) = MacroUserIdStr::parse_from_str(user) else {
            return false;
        };
        // A failed evaluation leaves Contracts off rather than open.
        flags
            .load(&user)
            .await
            .is_ok_and(|snapshot| snapshot.is_enabled(CONTRACTS_FLAG))
    }

    #[tracing::instrument(name = "contracts.accounts.sender", skip_all, err)]
    async fn sender(&self, user: &str) -> Result<Sender, Report> {
        let id = MacroUserIdStr::parse_from_str(user)
            .map_err(|error| rootcause::report!("the user id does not parse: {error:?}"))?;
        let email = id.email_str().to_owned();
        let stored = macro_db_client::user::get_user_name::get_user_name(&self.pool, user)
            .await
            .map_err(|error| error.into_rootcause())?;

        let parts = [stored.first_name, stored.last_name];
        let full = parts
            .iter()
            .flatten()
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        // Someone who never set a name is known by their address.
        let name = if full.is_empty() { email.clone() } else { full };
        Ok(Sender { name, email })
    }

    #[tracing::instrument(
        name = "contracts.accounts.allow_mail",
        skip_all,
        fields(messages),
        err
    )]
    async fn allow_mail(&self, user: &str, messages: u32) -> Result<bool, Report> {
        let config = RateLimitConfig {
            max_count: DAILY_MAIL,
            window: MAIL_WINDOW,
        };
        // The limiter counts one at a time, so a packet with many readers
        // takes that many counts. A refusal part-way gives back what was
        // counted, so a refused send costs the sender nothing.
        let mut counted = Vec::new();
        for _ in 0..messages {
            let key = RateLimitKey::builder(&"contracts-mail-per-user")
                .append(&user)
                .finish();
            match self.limiter.check_rate_limit(key, config.clone()).await? {
                Ok(ticket) => counted.push(ticket),
                Err(_) => {
                    for ticket in counted {
                        self.limiter.rollback_ticket(ticket).await?;
                    }
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
