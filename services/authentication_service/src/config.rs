use std::sync::LazyLock;

use crate::account_link_state::AccountLinkStateKey;
use crate::service::signup_policy::SignupPolicy;
use anyhow::Context;
use database_env_vars::{DatabaseUrl, RedisUri};
use gtm_invite::domain::models::{GtmInviteConfig, PromoCode};
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::{env_vars, maybe_env_vars};

// BASE_URL config value. This is validated when creating the config in main.rs
pub static BASE_URL: LazyLock<String> = LazyLock::new(|| {
    BaseUrl::new()
        .expect("BASE_URL must be provided via APP_SECRETS_JSON or env")
        .as_ref()
        .to_string()
});

env_vars! {
    pub struct BaseUrl;
    pub struct FusionAuthApiSecretKey;
    pub struct FusionAuthClientId;
    pub struct FusionAuthClientSecretKey;
    pub struct FusionAuthBaseUrl;
    pub struct FusionAuthOauthRedirectUri;
    pub struct GoogleClientId;
    pub struct GoogleClientSecretKey;
    pub struct StripeSecretKey;
    pub struct ServiceInternalAuthKey;
    pub struct GithubClientId;
    pub struct GithubClientSecret;
    pub struct GithubIdpId;
    /// HMAC-SHA256 key for the signed `state` on account-link OAuth requests:
    /// at least 32 bytes of random data. See `account_link_state`.
    pub struct AccountLinkStateSecret;
    pub struct StripePriceId;
    /// Comma-separated Kafka bootstrap servers for the macro event broker.
    pub struct KafkaBrokers;
}

maybe_env_vars! {
    /// Browser-reachable FusionAuth origin used for OAuth authorization redirects.
    pub struct FusionAuthPublicUrl;
    pub struct MicrosoftClientId;
    pub struct MicrosoftClientSecret;
    pub struct MicrosoftTenantId;
    pub struct MicrosoftTokenKmsKeyId;
    /// KMS key that encrypts users' Cursor API keys. Deliberately not the
    /// Microsoft one: sharing it would grant whatever decrypts Cursor keys
    /// access to the key protecting everyone's mailbox credentials.
    ///
    /// Optional *here* only because Pulumi injects it into the task
    /// definition rather than Doppler, and the Doppler config validator
    /// deserializes this struct from Doppler alone — a required field it
    /// cannot see fails CI. The service still refuses to start without it;
    /// see [`Config::cursor_api_key_kms_key_id`], which also reads the
    /// process environment because `MacroConfig` does not fall back to it
    /// when `APP_SECRETS_JSON` is present.
    pub struct CursorApiKeyKmsKeyId;
    /// Dedicated CMK for encrypted Codex OAuth envelopes, injected by infrastructure.
    pub struct CodexOauthKmsKeyId;
    pub struct GaMeasurementId;
    pub struct GaApiSecret;
    pub struct MetaPixelId;
    pub struct MetaAccessToken;
    pub struct MetaTestEventCode;
    pub struct PosthogApiKey;
    pub struct PosthogHost;
    pub struct LoopsApiKey;
    /// JSON array of exact email addresses allowed to sign up in Develop.
    pub struct DevelopmentSignupAllowlistJson;
    /// Stripe promotion code GTM invite links grant at checkout. Defaults to `1MF`.
    pub struct GtmInvitePromoCode;
    /// Hours a GTM invite link stays openable after creation. Defaults to 48.
    pub struct GtmInviteLinkTtlHours;
    /// `true` where a Firecracker computer fleet runs: this service then takes
    /// back the agent teammates of computers released after a failed first
    /// start. Absent means off: no worker runs.
    pub struct ComputersAgentEffects;
    /// Stripe price id of the original $200/month Max seat. Optional so the
    /// service can deploy before a Max price exists in Stripe; with no Max
    /// price, Max checkout and plan changes answer 400. Once
    /// `STRIPE_MAX_MONTHLY_PRICE_ID` is set it is no longer sold, and its
    /// subscribers keep it as a legacy Max price.
    pub struct StripeMaxPriceId;
    /// Stripe price id of the month-to-month Max seat ($220). Replaces
    /// `STRIPE_MAX_PRICE_ID` for new monthly Max seats when set.
    pub struct StripeMaxMonthlyPriceId;
    /// Stripe price id of the annual Max seat ($200/month billed yearly).
    /// Until it is set, annual Max checkout answers 400.
    pub struct StripeMaxYearlyPriceId;
    /// Stripe price id of the month-to-month Business seat ($90). Until it
    /// is set, monthly Business checkout answers 400.
    pub struct StripeBusinessMonthlyPriceId;
    /// Stripe price id of the annual Business seat ($80/month billed
    /// yearly). Until it is set, annual Business checkout answers 400.
    pub struct StripeBusinessYearlyPriceId;
    /// Stripe price ids for Macro computers, one per size and billing
    /// interval. Absent as a group means computers are not sold here.
    pub struct StripeComputerStandardMonthlyPriceId;
    pub struct StripeComputerLargeMonthlyPriceId;
    pub struct StripeComputerXlMonthlyPriceId;
    pub struct StripeComputerStandardYearlyPriceId;
    pub struct StripeComputerLargeYearlyPriceId;
    pub struct StripeComputerXlYearlyPriceId;
    /// The residential proxy pool agent teammates' browsers may exit
    /// through: a URL template whose username or password takes the
    /// agent's sticky `{session}`, and optionally `{country}` / `{COUNTRY}`
    /// (`team_agents::domain::browser_network::ProxyPoolTemplate`). Secret.
    /// Absent means residential isn't offered here: setting it is refused,
    /// and an agent left on it gets no browser rather than a direct one.
    pub struct AgentBrowserProxyPoolUrl;
}

/// The configuration parameters for the application.
///
/// These can either be passed on the command line, or pulled from environment variables.
/// The latter is preferred as environment variables are one of the recommended ways to
/// populate the Docker container
///
/// See `.env.sample` in document-storage-service root for details.
#[derive(macro_config::MacroConfig)]
// #[macro_config::from_ref_all]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// Admit new Outlook accounts only after the deployment is ready. Reconnect is separate.
    #[macro_config_default(false)]
    pub outlook_connections_enabled: bool,
    /// Default-off quota admission and prospective usage counting.
    #[macro_config_default(ai_billing::AiUsageEnforcement::Disabled)]
    pub enable_ai_usage_enforcement: ai_billing::AiUsageEnforcement,
    /// Default-off settlement of usage past allowances: prepaid credit
    /// consumption and Stripe overage collection. This service owns Stripe, so
    /// its policy decides every settlement, however it was requested.
    #[macro_config_default(ai_billing::AiUsageBilling::Disabled)]
    pub enable_ai_usage_billing: ai_billing::AiUsageBilling,
    /// The free plan's hard monthly AI cap, in cents at provider cost.
    /// Mandatory; set in Doppler.
    pub ai_usage_free_included_allowance_cents: ai_billing::IncludedAllowanceCents,
    /// In-plan AI allowance per Premium seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_included_allowance_cents: ai_billing::IncludedAllowanceCents,
    /// In-plan AI allowance per Business seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_business_included_allowance_cents: ai_billing::IncludedAllowanceCents,
    /// In-plan AI allowance per Max seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_max_included_allowance_cents: ai_billing::IncludedAllowanceCents,
    /// Markup on paid AI usage past the allowance, as a whole percent of
    /// provider cost. Mandatory; set in Doppler.
    pub ai_usage_overage_markup_percent: ai_billing::OverageMarkupPercent,
    #[allow(dead_code)]
    pub base_url: BaseUrl,
    /// The connection URL for the Postgres database this application should use.
    pub database_url: DatabaseUrl,
    /// The Redis URI for the Redis this application should use.
    pub redis_uri: RedisUri,
    /// FusionAuth API key secret name
    pub fusionauth_api_key_secret_key: FusionAuthApiSecretKey,
    /// FusionAuth client id
    pub fusionauth_client_id: FusionAuthClientId,
    /// FusionAuth client secret key
    pub fusionauth_client_secret_key: FusionAuthClientSecretKey,
    /// FusionAuth base url
    pub fusionauth_base_url: FusionAuthBaseUrl,
    /// Browser-reachable FusionAuth URL. Falls back to the API base URL when unset.
    pub fusionauth_public_url: FusionAuthPublicUrl,
    /// FusionAuth oauth redirect uri
    pub fusionauth_oauth_redirect_uri: FusionAuthOauthRedirectUri,
    /// Google client id
    pub google_client_id: GoogleClientId,
    /// Google client secret key
    pub google_client_secret_key: GoogleClientSecretKey,
    /// Microsoft OAuth client ID.
    pub microsoft_client_id: MicrosoftClientId,
    /// Microsoft OAuth client secret.
    pub microsoft_client_secret: MicrosoftClientSecret,
    /// Microsoft Entra tenant ID.
    pub microsoft_tenant_id: MicrosoftTenantId,
    /// KMS key used to encrypt Microsoft refresh-token data keys.
    pub microsoft_token_kms_key_id: MicrosoftTokenKmsKeyId,
    /// KMS key used to encrypt users' Cursor API keys. Required in practice —
    /// read through [`Config::cursor_api_key_kms_key_id`], which refuses an
    /// absent or blank value at startup.
    pub cursor_api_key_kms_key_id: CursorApiKeyKmsKeyId,
    /// Dedicated Codex envelope encryption CMK; absent deployments return 503 for Codex.
    pub codex_oauth_kms_key_id: CodexOauthKmsKeyId,
    /// Stripe secret key
    pub stripe_secret_key: StripeSecretKey,
    /// The port to listen for HTTP requests on.
    #[macro_config_default(8080)]
    pub port: usize,
    /// The environment we are in
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// Dev only: comma-separated Macro user ids that get computers without the
    /// PostHog flag. Refused in production.
    pub computers_rollout_allowlist: Option<String>,
    /// The internal auth key used by other services
    pub service_internal_auth_key: ServiceInternalAuthKey,
    /// The github client id
    pub github_client_id: GithubClientId,
    /// The github client secret
    pub github_client_secret: GithubClientSecret,
    /// The github idp id
    pub github_idp_id: GithubIdpId,
    /// Signs the `state` carried through account-link OAuth flows. Checked
    /// for length by [`Config::account_link_state_key`] at startup.
    pub account_link_state_secret: AccountLinkStateSecret,
    /// GA4 Measurement ID (optional, e.g., "G-XXXXXXXXXX")
    pub ga_measurement_id: GaMeasurementId,
    /// GA4 Measurement Protocol API secret (optional)
    pub ga_api_secret: GaApiSecret,
    /// Meta Pixel ID (optional)
    pub meta_pixel_id: MetaPixelId,
    /// Meta Conversions API access token (optional)
    pub meta_access_token: MetaAccessToken,
    /// Meta test event code for testing (optional)
    pub meta_test_event_code: MetaTestEventCode,
    /// PostHog API key (optional)
    pub posthog_api_key: PosthogApiKey,
    /// PostHog host (optional)
    pub posthog_host: PosthogHost,
    /// Loops API key (optional). When set, Macro sign-ups are added to our
    /// Loops audience.
    pub loops_api_key: LoopsApiKey,
    /// JSON array of exact non-Macro email addresses allowed to sign up in Develop.
    ///
    /// All `@macro.com` email addresses are allowed by the Develop policy automatically.
    pub development_signup_allowlist_json: DevelopmentSignupAllowlistJson,
    /// Whether Develop allows every public signup without reading
    /// `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON`. Production and Local ignore it.
    #[macro_config_default(false)]
    pub development_bypass_signup_allowlist: bool,
    /// Stripe promotion code applied at checkout for accounts that signed up
    /// through a GTM invite link (optional, defaults to `1MF`).
    pub gtm_invite_promo_code: GtmInvitePromoCode,
    /// Hours a GTM invite link can be opened and redeemed (optional, defaults to 48).
    pub gtm_invite_link_ttl_hours: GtmInviteLinkTtlHours,
    /// Whether the computers agents worker runs (see [`ComputersAgentEffects`]).
    pub computers_agent_effects: ComputersAgentEffects,
    /// The stripe price id for the Premium plan seat
    pub stripe_price_id: StripePriceId,
    /// The stripe price id for the original Max plan seat (optional, see
    /// [`StripeMaxPriceId`])
    pub stripe_max_price_id: StripeMaxPriceId,
    /// Month-to-month Max seat price (optional, see [`StripeMaxMonthlyPriceId`]).
    pub stripe_max_monthly_price_id: StripeMaxMonthlyPriceId,
    /// Annual Max seat price (optional, see [`StripeMaxYearlyPriceId`]).
    pub stripe_max_yearly_price_id: StripeMaxYearlyPriceId,
    /// Month-to-month Business seat price (optional, see
    /// [`StripeBusinessMonthlyPriceId`]).
    pub stripe_business_monthly_price_id: StripeBusinessMonthlyPriceId,
    /// Annual Business seat price (optional, see
    /// [`StripeBusinessYearlyPriceId`]).
    pub stripe_business_yearly_price_id: StripeBusinessYearlyPriceId,
    /// Macro computer prices: all six or none, independent of fleet attachment.
    pub stripe_computer_standard_monthly_price_id: StripeComputerStandardMonthlyPriceId,
    pub stripe_computer_large_monthly_price_id: StripeComputerLargeMonthlyPriceId,
    pub stripe_computer_xl_monthly_price_id: StripeComputerXlMonthlyPriceId,
    pub stripe_computer_standard_yearly_price_id: StripeComputerStandardYearlyPriceId,
    pub stripe_computer_large_yearly_price_id: StripeComputerLargeYearlyPriceId,
    pub stripe_computer_xl_yearly_price_id: StripeComputerXlYearlyPriceId,
    /// Days a Macro computer whose billing ended keeps its disk, restorable,
    /// before it is destroyed.
    #[macro_config_default(14)]
    pub computer_retention_days: u32,
    /// Days a Macro computer keeps running on a past-due subscription before
    /// it is turned off.
    #[macro_config_default(7)]
    pub computer_past_due_grace_days: u32,
    /// The internal api key
    pub internal_api_key: InternalApiKey,
    /// Comma-separated Kafka bootstrap servers for the macro event broker.
    pub kafka_brokers: KafkaBrokers,
    /// Agent teammates' residential proxy pool (optional, see
    /// [`AgentBrowserProxyPoolUrl`]).
    pub agent_browser_proxy_pool_url: AgentBrowserProxyPoolUrl,
    /// Whether Gmail link consent requests the Google Calendar scope. Off by
    /// default so deployed environments don't ask users for a scope the
    /// calendar feature isn't using yet.
    #[macro_config_default(false)]
    pub calendar_scope_enabled: bool,
}

/// Complete Microsoft OAuth credentials used to enable Outlook account linking.
pub(crate) struct MicrosoftCredentials {
    pub(crate) client_id: String,
    pub(crate) client_secret: String,
    pub(crate) tenant_id: String,
    pub(crate) token_kms_key_id: String,
}

/// Parse a configured Stripe price id, rejecting anything but `price_` and a safe suffix.
///
/// `stripe::PriceId` accepts any string, so malformed configuration fails here instead.
pub fn configured_price_id(value: &str) -> anyhow::Result<stripe::PriceId> {
    anyhow::ensure!(
        lazy_regex::regex_is_match!(r"^price_[A-Za-z0-9_]{1,64}$", value),
        "Stripe price id {value:?} must match ^price_[A-Za-z0-9_]{{1,64}}$"
    );
    Ok(value.parse()?)
}

impl Config {
    /// The AI pricing every billing component is composed with. Every value
    /// is validated when the configuration loads.
    pub fn ai_pricing(&self) -> ai_billing::AiPricing {
        ai_billing::AiPricing::new(
            ai_billing::PlanAllowances {
                free: self.ai_usage_free_included_allowance_cents,
                premium: self.ai_usage_included_allowance_cents,
                business: self.ai_usage_business_included_allowance_cents,
                max: self.ai_usage_max_included_allowance_cents,
            },
            self.ai_usage_overage_markup_percent,
        )
    }

    /// Reject partial price groups independently of physical fleet attachment.
    pub fn validate_computer_config(&self) -> anyhow::Result<()> {
        let prices = [
            (
                "STRIPE_COMPUTER_STANDARD_MONTHLY_PRICE_ID",
                self.stripe_computer_standard_monthly_price_id.value(),
            ),
            (
                "STRIPE_COMPUTER_LARGE_MONTHLY_PRICE_ID",
                self.stripe_computer_large_monthly_price_id.value(),
            ),
            (
                "STRIPE_COMPUTER_XL_MONTHLY_PRICE_ID",
                self.stripe_computer_xl_monthly_price_id.value(),
            ),
            (
                "STRIPE_COMPUTER_STANDARD_YEARLY_PRICE_ID",
                self.stripe_computer_standard_yearly_price_id.value(),
            ),
            (
                "STRIPE_COMPUTER_LARGE_YEARLY_PRICE_ID",
                self.stripe_computer_large_yearly_price_id.value(),
            ),
            (
                "STRIPE_COMPUTER_XL_YEARLY_PRICE_ID",
                self.stripe_computer_xl_yearly_price_id.value(),
            ),
        ];
        if prices.iter().any(|(_, value)| value.is_some()) {
            for (name, value) in prices {
                anyhow::ensure!(
                    nonblank_value(value).is_some(),
                    "{name} is required when any computer price is set"
                );
            }
        }
        Ok(())
    }

    /// The computers rollout allowlist; refused in production.
    pub fn computer_rollout_allowlist(
        &self,
    ) -> anyhow::Result<hosted_runtimes::domain::rollout::RolloutAllowlist> {
        Ok(hosted_runtimes::outbound::rollout_allowlist::configured(
            self.computers_rollout_allowlist.as_deref(),
            self.environment,
        )?)
    }

    /// Macro computers' retention and past-due grace.
    pub fn computer_billing_policy(
        &self,
    ) -> anyhow::Result<hosted_runtimes::domain::lifecycle::BillingPolicy> {
        Ok(
            hosted_runtimes::domain::lifecycle::BillingPolicy::from_days(
                self.computer_retention_days,
                self.computer_past_due_grace_days,
            )?,
        )
    }

    /// Whether this deployment runs the computers agents worker: off unless
    /// `COMPUTERS_AGENT_EFFECTS` is `true`; any other value fails startup.
    pub fn computer_agent_effects(&self) -> anyhow::Result<bool> {
        match self.computers_agent_effects.value() {
            None => Ok(false),
            Some("true") => Ok(true),
            Some("false") => Ok(false),
            Some(other) => {
                anyhow::bail!("COMPUTERS_AGENT_EFFECTS must be true or false, not {other:?}")
            }
        }
    }

    /// The Stripe price of each computer size per billing interval.
    pub fn computer_prices(
        &self,
    ) -> anyhow::Result<crate::domain::computer_billing::ComputerPrices> {
        self.validate_computer_config()?;
        let price = |id: Option<&str>| id.map(configured_price_id).transpose();
        Ok(crate::domain::computer_billing::ComputerPrices {
            standard: crate::domain::computer_billing::IntervalPrices {
                monthly: price(self.stripe_computer_standard_monthly_price_id.value())?,
                yearly: price(self.stripe_computer_standard_yearly_price_id.value())?,
            },
            large: crate::domain::computer_billing::IntervalPrices {
                monthly: price(self.stripe_computer_large_monthly_price_id.value())?,
                yearly: price(self.stripe_computer_large_yearly_price_id.value())?,
            },
            xl: crate::domain::computer_billing::IntervalPrices {
                monthly: price(self.stripe_computer_xl_monthly_price_id.value())?,
                yearly: price(self.stripe_computer_xl_yearly_price_id.value())?,
            },
        })
    }

    /// The residential proxy pool, or none where it isn't configured. A set
    /// value that isn't a usable template fails, never quietly none; the
    /// error names the variable, never its value.
    pub fn browser_proxy_pool(
        &self,
    ) -> anyhow::Result<Option<team_agents::domain::browser_network::ProxyPoolTemplate>> {
        nonblank_value(self.agent_browser_proxy_pool_url.value())
            .map(|template| {
                team_agents::domain::browser_network::ProxyPoolTemplate::parse(template)
                    .with_context(|| "AGENT_BROWSER_PROXY_POOL_URL is not a usable pool template")
            })
            .transpose()
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let enforcement = ai_usage::config::load_ai_usage_enforcement()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let billing = ai_billing::config::load_ai_usage_billing()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let mut config = macro_config::ConfigLoader::load::<Config>()
            .context("failed to load authentication service config")?;
        config.enable_ai_usage_enforcement = enforcement;
        config.enable_ai_usage_billing = billing;
        config.computer_prices()?;
        config.browser_proxy_pool()?;
        Ok(config)
    }

    /// The KMS key that encrypts Cursor API keys.
    ///
    /// # Errors
    /// If it is unset or blank. There is no "this deployment does not accept
    /// Cursor keys" mode to fall back to: registering a key is a plain
    /// feature of the settings surface, and a service that cannot encrypt one
    /// should fail at startup rather than at the first user who tries.
    pub(crate) fn cursor_api_key_kms_key_id(&self) -> anyhow::Result<String> {
        // `MacroConfig` will not see a Pulumi-injected process env var once
        // Doppler's `APP_SECRETS_JSON` is present. Re-read through the env-var
        // type, which does fall back to process env.
        let from_process_env = CursorApiKeyKmsKeyId::new();
        resolve_cursor_api_key_kms_key_id(
            &self.cursor_api_key_kms_key_id,
            from_process_env
                .as_ref()
                .and_then(CursorApiKeyKmsKeyId::value),
        )
    }

    /// Resolve the dedicated CMK, including Pulumi-injected process environment.
    pub(crate) fn codex_oauth_kms_key_id(&self) -> Option<String> {
        let process = CodexOauthKmsKeyId::new();
        nonblank_value(self.codex_oauth_kms_key_id.value())
            .or_else(|| {
                process
                    .as_ref()
                    .and_then(CodexOauthKmsKeyId::value)
                    .and_then(|value| nonblank_value(Some(value)))
            })
            .map(str::to_owned)
    }

    /// The key that signs and verifies account-link OAuth state.
    ///
    /// # Errors
    /// If the configured secret is blank or shorter than 32 bytes.
    pub(crate) fn account_link_state_key(&self) -> anyhow::Result<AccountLinkStateKey> {
        AccountLinkStateKey::new(self.account_link_state_secret.as_ref())
    }

    /// Checks the account-link signing secret without exposing it. Public for
    /// the Doppler config check binary.
    pub fn validate_account_link_state_secret(&self) -> anyhow::Result<()> {
        self.account_link_state_key().map(drop)
    }

    /// The PostHog project key, when one is configured. A blank value counts
    /// as none, so a deployment can switch PostHog off where its environment
    /// file is shared with services that require a key.
    pub(crate) fn posthog_api_key(&self) -> Option<&str> {
        nonblank_value(self.posthog_api_key.value())
    }

    /// Resolves Microsoft credentials, enforcing that all values are configured together.
    pub(crate) fn microsoft_credentials(&self) -> anyhow::Result<Option<MicrosoftCredentials>> {
        resolve_microsoft_credentials(
            &self.microsoft_client_id,
            &self.microsoft_client_secret,
            &self.microsoft_tenant_id,
            &self.microsoft_token_kms_key_id,
        )
    }

    /// Resolves the signup policy for the configured environment.
    pub(crate) fn signup_policy(&self) -> anyhow::Result<SignupPolicy> {
        self.signup_policy_for_environment(self.environment)
    }

    /// Resolves the signup policy for an explicit environment. Public for the
    /// Doppler config check binary, which validates both environments.
    pub fn signup_policy_for_environment(
        &self,
        environment: Environment,
    ) -> anyhow::Result<SignupPolicy> {
        resolve_signup_policy(
            environment,
            self.development_bypass_signup_allowlist,
            &self.development_signup_allowlist_json,
        )
    }

    /// Resolves the offer GTM invite links carry.
    pub(crate) fn gtm_invite_config(&self) -> anyhow::Result<GtmInviteConfig> {
        resolve_gtm_invite_config(&self.gtm_invite_promo_code, &self.gtm_invite_link_ttl_hours)
    }
}

fn resolve_microsoft_credentials(
    client_id: &MicrosoftClientId,
    client_secret: &MicrosoftClientSecret,
    tenant_id: &MicrosoftTenantId,
    token_kms_key_id: &MicrosoftTokenKmsKeyId,
) -> anyhow::Result<Option<MicrosoftCredentials>> {
    let client_id = nonblank_value(client_id.value());
    let client_secret = nonblank_value(client_secret.value());
    let tenant_id = nonblank_value(tenant_id.value());
    let token_kms_key_id = nonblank_value(token_kms_key_id.value());

    match (client_id, client_secret, tenant_id) {
        (None, None, None) => Ok(None),
        (Some(client_id), Some(client_secret), Some(tenant_id)) => {
            let token_kms_key_id = token_kms_key_id.context(
                "MICROSOFT_TOKEN_KMS_KEY_ID must be set to a nonblank value when Microsoft OAuth is enabled",
            )?;
            Ok(Some(MicrosoftCredentials {
                client_id: client_id.to_owned(),
                client_secret: client_secret.to_owned(),
                tenant_id: tenant_id.to_owned(),
                token_kms_key_id: token_kms_key_id.to_owned(),
            }))
        }
        _ => anyhow::bail!(
            "MICROSOFT_CLIENT_ID, MICROSOFT_CLIENT_SECRET, and MICROSOFT_TENANT_ID must all be set to nonblank values or all be unset"
        ),
    }
}

fn resolve_signup_policy(
    environment: Environment,
    development_bypass_signup_allowlist: bool,
    development_signup_allowlist_json: &DevelopmentSignupAllowlistJson,
) -> anyhow::Result<SignupPolicy> {
    match environment {
        Environment::Production | Environment::Local => Ok(SignupPolicy::allow_all()),
        Environment::Develop if development_bypass_signup_allowlist => {
            Ok(SignupPolicy::allow_all())
        }
        Environment::Develop => {
            let raw_allowlist = nonblank_value(development_signup_allowlist_json.value())
                .context("DEVELOPMENT_SIGNUP_ALLOWLIST_JSON is required in Develop")?;
            SignupPolicy::from_allowlist_json(raw_allowlist)
                .context("DEVELOPMENT_SIGNUP_ALLOWLIST_JSON is invalid")
        }
    }
}

/// The promotion code applied when `GTM_INVITE_PROMO_CODE` is unset: 100% off
/// the first month, created in Stripe for exactly this program.
const DEFAULT_GTM_INVITE_PROMO_CODE: &str = "1MF";
/// How long an invite link stays usable when `GTM_INVITE_LINK_TTL_HOURS` is unset.
const DEFAULT_GTM_INVITE_LINK_TTL_HOURS: i64 = 48;
/// Free months the default promotion grants, for user-facing copy.
const GTM_INVITE_FREE_MONTHS: u8 = 1;

fn resolve_gtm_invite_config(
    promo_code: &GtmInvitePromoCode,
    link_ttl_hours: &GtmInviteLinkTtlHours,
) -> anyhow::Result<GtmInviteConfig> {
    let promo_code: PromoCode = nonblank_value(promo_code.value())
        .unwrap_or(DEFAULT_GTM_INVITE_PROMO_CODE)
        .parse()
        .context("GTM_INVITE_PROMO_CODE is invalid")?;
    let link_ttl_hours: i64 = match nonblank_value(link_ttl_hours.value()) {
        Some(hours) => hours
            .trim()
            .parse()
            .context("GTM_INVITE_LINK_TTL_HOURS must be a whole number of hours")?,
        None => DEFAULT_GTM_INVITE_LINK_TTL_HOURS,
    };
    if link_ttl_hours <= 0 {
        anyhow::bail!("GTM_INVITE_LINK_TTL_HOURS must be positive");
    }
    Ok(GtmInviteConfig {
        promo_code,
        link_ttl: chrono::Duration::hours(link_ttl_hours),
        free_months: GTM_INVITE_FREE_MONTHS,
    })
}

fn nonblank_value(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

/// Pulumi injects `CURSOR_API_KEY_KMS_KEY_ID` as a container env var, not
/// through Doppler. ECS always has `APP_SECRETS_JSON`, and `MacroConfig` will
/// not look at process env once that blob is present, so the field on `Config`
/// is unset in deployed environments. `CursorApiKeyKmsKeyId::new()` still
/// falls back to process env, which is what `process_env` is.
fn resolve_cursor_api_key_kms_key_id(
    configured: &CursorApiKeyKmsKeyId,
    process_env: Option<&str>,
) -> anyhow::Result<String> {
    nonblank_value(configured.value())
        .or_else(|| nonblank_value(process_env))
        .map(str::to_owned)
        .context("CURSOR_API_KEY_KMS_KEY_ID is required")
}

#[cfg(test)]
mod test;
