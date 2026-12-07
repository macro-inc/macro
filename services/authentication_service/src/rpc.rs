//! The internal API other services call over gRPC: this service's
//! implementation of `authentication_service_rpc`'s [`ProviderTokens`],
//! [`AccountLinks`] and [`AiBilling`], which
//! `authentication_service_rpc::server::add_services` serves.
//!
//! The logic of each call lives here; the old `/internal/*` REST handlers
//! are thin wrappers over the same functions until they are removed.
//!
//! [`ProviderTokens`]: authentication_service_rpc::ProviderTokens
//! [`AccountLinks`]: authentication_service_rpc::AccountLinks
//! [`AiBilling`]: authentication_service_rpc::AiBilling

use std::future::Future;
use std::sync::Arc;

use ai_billing_core::{BillingError, BillingPeriod, BillingService, PaymentGateway};
use fusionauth::FusionAuthClient;
use github_core::models::GithubError;
use github_core::ports::GithubLinkService;
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};

use crate::domain::microsoft::MicrosoftAuth;

pub(crate) mod account_links;
pub(crate) mod ai_billing;
pub(crate) mod provider_tokens;

#[cfg(test)]
mod fakes;
#[cfg(test)]
pub(crate) mod fusionauth_fixture;

/// The internal API over this service's FusionAuth client, Microsoft grants,
/// GitHub links and AI billing. One value implements all three services.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
pub(crate) struct AuthRpc<Github, Billing, Payments> {
    /// FusionAuth, which holds the Google grants.
    pub(crate) auth_client: Arc<FusionAuthClient>,
    /// Outlook grants; `None` where Microsoft OAuth is not configured.
    pub(crate) microsoft_auth: Option<Arc<dyn MicrosoftAuth>>,
    /// Users' GitHub account links.
    pub(crate) github: Arc<Github>,
    /// AI usage settlement.
    pub(crate) billing: Arc<Billing>,
    /// Stripe subscription periods.
    pub(crate) payments: Arc<Payments>,
}

/// What the internal API needs of GitHub account links.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
pub(crate) trait GithubAccounts: Send + Sync + 'static {
    /// The user's GitHub token, checked against GitHub.
    fn user_access_token(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
    ) -> impl Future<Output = Result<github_core::models::GithubAccessToken, GithubError>> + Send;

    /// Unlink the user's GitHub account.
    fn delete_user_github_link(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
    ) -> impl Future<Output = Result<(), GithubError>> + Send;
}

impl<Service: GithubLinkService> GithubAccounts for Service {
    fn user_access_token(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
    ) -> impl Future<Output = Result<github_core::models::GithubAccessToken, GithubError>> + Send
    {
        GithubLinkService::get_user_access_token(self, user)
    }

    fn delete_user_github_link(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
    ) -> impl Future<Output = Result<(), GithubError>> + Send {
        GithubLinkService::delete_user_link(self, user)
    }
}

/// What the internal API needs of AI billing.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
pub(crate) trait Settlement: Send + Sync + 'static {
    /// Settle the AI usage of `user`'s payer.
    fn settle_payer(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), BillingError>> + Send;
}

impl<Service: BillingService> Settlement for Service {
    fn settle_payer(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), BillingError>> + Send {
        BillingService::settle(self, user)
    }
}

/// What the internal API needs of the payment provider.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
pub(crate) trait SubscriptionPeriods: Send + Sync + 'static {
    /// The current period of `customer_id`'s subscription in `scope`.
    fn current_period(
        &self,
        customer_id: &str,
        scope: ai_billing_core::SubscriptionScope,
    ) -> impl Future<Output = Result<Option<BillingPeriod>, BillingError>> + Send;
}

impl<Gateway: PaymentGateway> SubscriptionPeriods for Gateway {
    fn current_period(
        &self,
        customer_id: &str,
        scope: ai_billing_core::SubscriptionScope,
    ) -> impl Future<Output = Result<Option<BillingPeriod>, BillingError>> + Send {
        PaymentGateway::subscription_period(self, customer_id, scope)
    }
}
