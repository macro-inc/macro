//! Sign-in budgets counted in the shared rate limit store.

#[cfg(test)]
mod test;

use rate_limit_core::{RateLimitConfig, RateLimitKey, RateLimitService};
use rootcause::compat::anyhow1::IntoAnyhow;
use tracing::Instrument;

use crate::domain::{
    ports::{SignInBudgets, SignInBudgetsFuture},
    sign_in_budgets::{SignInBudget, SignInBudgetOutcome, SignInBudgetScope},
};

/// Prefix of every sign-in budget key in the store.
const KEY_PREFIX: &str = "mcp_oauth.email_code_requests";

/// Sign-in budgets as fixed windows in a [`RateLimitService`], so every
/// replica counts against the same budgets.
pub struct RateLimitedSignInBudgets<Limiter> {
    limiter: Limiter,
}

impl<Limiter: RateLimitService> RateLimitedSignInBudgets<Limiter> {
    /// Counts budgets with `limiter`.
    pub fn new(limiter: Limiter) -> Self {
        Self { limiter }
    }
}

/// What kind of caller `budget` counts, without naming the caller.
fn scope_kind(budget: &SignInBudget) -> &'static str {
    match budget.scope {
        SignInBudgetScope::Network(_) => "network",
        SignInBudgetScope::Session(_) => "session",
    }
}

/// The store key of `budget`: its scope and window, since one scope has
/// budgets of several windows.
fn budget_key(budget: &SignInBudget) -> RateLimitKey {
    let builder = RateLimitKey::builder(&KEY_PREFIX).append(&scope_kind(budget));
    match &budget.scope {
        SignInBudgetScope::Network(network) => builder.append(&network.to_string()),
        SignInBudgetScope::Session(session_id) => builder.append(&session_id.as_str()),
    }
    .append(&budget.limit.window.as_secs())
    .finish()
}

impl<Limiter: RateLimitService> SignInBudgets for RateLimitedSignInBudgets<Limiter> {
    fn spend<'a>(&'a self, budgets: &'a [SignInBudget]) -> SignInBudgetsFuture<'a> {
        let span = tracing::info_span!(
            "mcp_oauth.sign_in_budgets.spend",
            budgets = budgets.len(),
            exhausted = tracing::field::Empty,
        );
        Box::pin(
            async move {
                let mut spent = Vec::with_capacity(budgets.len());
                for budget in budgets {
                    let config =
                        RateLimitConfig::new(u64::from(budget.limit.max), budget.limit.window);
                    let checked = self
                        .limiter
                        .check_rate_limit(budget_key(budget), config)
                        .await;
                    let outcome = match checked {
                        Ok(Ok(ticket)) => {
                            spent.push(ticket);
                            continue;
                        }
                        Ok(Err(_exceeded)) => {
                            tracing::Span::current().record(
                                "exhausted",
                                format!(
                                    "{}/{}s",
                                    scope_kind(budget),
                                    budget.limit.window.as_secs()
                                ),
                            );
                            Ok(SignInBudgetOutcome::Exhausted)
                        }
                        Err(error) => Err(error.into_anyhow()),
                    };
                    // All or none: give back what this request already took.
                    for ticket in spent {
                        self.limiter
                            .rollback_ticket(ticket)
                            .await
                            .inspect_err(|error| {
                                tracing::warn!(error = ?error, "could not return a sign-in budget");
                            })
                            .ok();
                    }
                    return outcome;
                }
                Ok(SignInBudgetOutcome::Spent)
            }
            .instrument(span),
        )
    }
}
