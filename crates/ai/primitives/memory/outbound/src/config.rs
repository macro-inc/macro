use feature_flags_outbound::{FlagSettings, FlagsSource};
pub use macro_env::Environment;
use macro_env_var::env_var;
use std::num::NonZeroU64;

pub struct Config {
    pub enable_ai_usage_enforcement: ai_usage_core::AiUsageEnforcement,
    /// The mandatory AI pricing shared with every other billing host.
    pub ai_pricing: ai_billing_core::AiPricing,
    pub environment: Environment,
    /// Where the shared tools read feature flags.
    pub flags: FlagSettings,
    pub database_url: String,
    pub user_id: String,
}

env_var!(
    pub struct EnvVars {
        pub DatabaseUrl,
        pub UserId,
        /// The free plan's hard monthly AI cap, cents at provider cost.
        pub AiUsageFreeIncludedAllowanceCents,
        /// In-plan AI allowance per Premium seat per period, cents at provider cost.
        pub AiUsageIncludedAllowanceCents,
        /// In-plan AI allowance per Business seat per period, cents at provider cost.
        pub AiUsageBusinessIncludedAllowanceCents,
        /// In-plan AI allowance per Max seat per period, cents at provider cost.
        pub AiUsageMaxIncludedAllowanceCents,
        /// Markup on paid AI usage past the allowance, a whole percent of provider cost.
        pub AiUsageOverageMarkupPercent,
    }
);

/// Where the shared tools read feature flags, typed as every service's config.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
struct FlagConfig {
    /// `FEATURE_FLAGS_SOURCE`: `posthog` (unset) or `flagpig` (local stacks).
    #[macro_config_default(FlagsSource::PostHog)]
    feature_flags_source: FlagsSource,
    /// `FEATURE_FLAGS_REFRESH_SECS`; unset keeps each reader's own interval.
    feature_flags_refresh_secs: Option<NonZeroU64>,
}

/// The flag settings from [`FlagConfig`] and `environment`.
fn flag_settings(environment: Environment) -> anyhow::Result<FlagSettings> {
    let config = macro_config::ConfigLoader::load::<FlagConfig>()
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let enable_ai_usage_enforcement = ai_usage_outbound::config::load_ai_usage_enforcement()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let environment = Environment::new_or_prod();
        let env_vars = EnvVars::new()?;

        let EnvVars {
            database_url,
            user_id,
            ai_usage_free_included_allowance_cents,
            ai_usage_included_allowance_cents,
            ai_usage_business_included_allowance_cents,
            ai_usage_max_included_allowance_cents,
            ai_usage_overage_markup_percent,
        } = env_vars;
        let ai_pricing = ai_billing_outbound::config::parse_ai_pricing(
            ai_billing_outbound::config::RawPlanAllowances {
                free: &ai_usage_free_included_allowance_cents,
                premium: &ai_usage_included_allowance_cents,
                business: &ai_usage_business_included_allowance_cents,
                max: &ai_usage_max_included_allowance_cents,
            },
            &ai_usage_overage_markup_percent,
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;

        Ok(Self {
            enable_ai_usage_enforcement,
            ai_pricing,
            environment,
            flags: flag_settings(environment)?,
            database_url: database_url.to_string(),
            user_id: user_id.to_string(),
        })
    }
}
