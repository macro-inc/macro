//! Configuration for the agent harness service, loaded via the standard
//! `macro_config` pattern so it gets a `doppler_config` validation binary.
//!
//! Required env vars are declared here as typed fields. The `doppler_config`
//! binary loads this `Config` from Doppler for both the dev and prod
//! environments, surfacing any missing or mistyped values at CI time.

use anyhow::Context;
use datastore_env_vars::{DatabaseUrl, RedisUri};
use entity_registry_core::NonUserOwners;
pub use macro_env::Environment;
use macro_uuid::Uuid;

use secretsmanager_client::LocalOrRemoteSecret;

#[cfg(test)]
pub(crate) mod test;

macro_env_var::env_vars!(
    /// Local static file bucket, read only when using local AWS.
    pub struct StaticStorageBucket;
    /// Comma-separated Kafka bootstrap servers.
    #[derive(Clone)]
    pub struct KafkaBrokers;
    /// PEM private key of the GitHub App installation tokens are minted with.
    pub struct GithubSyncAppPemSecretKey;
    /// RSA key Macro API tokens are signed with - the same one
    /// `authentication_service` signs with. The egress proxy mints
    /// short-lived tokens for session owners inline.
    pub struct MacroApiTokenPrivateSecretKey;
    /// Issuer stamped into minted Macro API tokens; must match what the
    /// validators expect.
    pub struct MacroApiTokenIssuer;
    /// Dedicated KMS key the public MCP OAuth broker encrypts the upstream
    /// tokens behind its authorization codes with.
    pub struct McpOauthKmsKeyId;
    /// The authentication service's internal key for its remaining HTTP
    /// internal routes (agent invites, removals and enrollment).
    pub struct AuthenticationServiceSecretKey;
    /// This service's PEM certificate for internal gRPC; its spiffe SAN
    /// names the service to the services it calls.
    pub struct InternalRpcCertificate;
    /// The PEM certificate (bundle) the services this one calls over
    /// internal gRPC are checked against.
    pub struct InternalRpcCaBundle;
    /// LiveKit project key the speech gateway signs inference-only tokens
    /// with.
    pub struct LivekitApiKey;
    /// LiveKit project secret; never leaves the speech gateway.
    pub struct LivekitApiSecret;
    /// The teammates control plane's operator key: the only credential
    /// `POST /internal/admin` accepts. Held by this service, the deploy
    /// workflows and operators; no other service has it.
    pub struct TeammatesOperatorKey;
    /// CapSolver account key `/brain/captcha` solves with; never leaves the
    /// gateway. Required and non-blank: agent teammates can always solve.
    pub struct CapsolverApiKey;
    /// Fireworks key `/brain/fireworks` forwards agent teammates' Kimi K3
    /// calls with (Doppler `shared_ai`); never leaves the gateway. Required
    /// and non-blank: the CAPTCHA run's model.
    pub struct FireworkApiKey;
    /// Macro's OpenAI key, which `/brain/openai` forwards agent teammates'
    /// Responses calls with (the same key `crates/ai/primitives/agent_loop` runs OpenAI
    /// models on); never leaves the gateway.
    pub struct OpenaiApiKey;
    /// Macro's shared Gemini key, which `/brain/google` forwards agent
    /// teammates' Gemini 4 Hydrogen calls with (the same key `crates/ai/primitives/agent_loop`
    /// runs Gemini on); never leaves the gateway.
    pub struct GoogleGenerativeAiApiKey;
    /// KMS key (alias or ARN) that encrypts the sign-ins of the residential
    /// proxies agent teammates' browsers exit through. Its key policy only
    /// allows the `agent-browser-proxy` encryption context.
    pub struct AgentBrowserProxyKmsKeyId;
);

macro_env_var::maybe_env_vars!(
    /// PostHog project token for feature flags and public MCP analytics. When
    /// unset, both are off.
    pub struct PosthogApiKey;
    /// PKCS#8 Ed25519 PEM for macrod operational log assertions.
    pub struct MacrodTelemetrySigningKey;
    /// Regional PostHog ingestion origin; defaults to the US origin.
    pub struct PosthogHost;
    /// Dedicated KMS key for encrypted per-owner Codex OAuth state.
    pub struct CodexOauthKmsKeyId;
    /// Rollout gate for sessions owned by a bot.
    pub struct EnableNonUserOwners;
    /// Dedicated Developer API credential for the Gemini 4 catalog.
    pub struct GoogleGeminiFrontierApiKey;
);

/// The PEM private key of [`InternalRpcCertificate`]. Secret: zeroized on
/// drop and never printed.
pub struct InternalRpcPrivateKey(zeroize::Zeroizing<String>);

impl<'de> serde::Deserialize<'de> for InternalRpcPrivateKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|key| Self(zeroize::Zeroizing::new(key)))
    }
}

impl std::fmt::Debug for InternalRpcPrivateKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

impl std::fmt::Debug for MacrodTelemetrySigningKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// The shortest idle timeout a deployment may set; see
/// [`Config::agent_session_idle_timeout`].
pub const MIN_AGENT_SESSION_IDLE_TIMEOUT_SECS: u64 = 30;

/// The configuration parameters for the agent harness service.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// PKCS#8 Ed25519 PEM signing key for macrod operational log assertions.
    pub macrod_telemetry_signing_key: MacrodTelemetrySigningKey,
    /// The Worker key ID that verifies macrod operational log assertions.
    pub macrod_telemetry_signing_key_id: Option<String>,
    /// Optional TypeSafe key for Command K classification and for routing
    /// unmentioned thread replies to agents.
    pub typesafe_api_key: jev_classifier_outbound::TypesafeApiKey,
    /// Optional Workers AI account for Clairic extraction and Auto mode's Clef Flash.
    pub cloudflare_account_id: universal_input_outbound::clairic::CloudflareAccountId,
    /// Workers AI token paired with the account ID.
    pub cloudflare_api_token: universal_input_outbound::clairic::CloudflareApiToken,
    /// Shared pool for sessions, chat, integrations, and routine workers.
    #[macro_config_default(30)]
    pub database_max_connections: u32,
    /// FusionAuth API origin used by the public MCP OAuth broker.
    pub fusionauth_base_url: FusionauthBaseUrl,
    /// FusionAuth application used for MCP sign-in.
    pub fusionauth_client_id: FusionauthClientId,
    /// Secret name of the FusionAuth API credential.
    pub fusionauth_api_key_secret_key: FusionauthApiKeySecretKey,
    /// Secret name of the FusionAuth OAuth client credential.
    pub fusionauth_client_secret_key: FusionauthClientSecretKey,
    /// Google OAuth application used by MCP sign-in.
    pub google_client_id: GoogleClientId,
    /// Secret name of the Google OAuth client credential.
    pub google_client_secret_key: GoogleClientSecretKey,
    /// Token served at `/.well-known/openai-apps-challenge`.
    pub openai_domain_verification_token: OpenaiDomainVerificationToken,
    /// Browser-reachable FusionAuth origin, when different from the API.
    pub fusionauth_public_url: FusionauthPublicUrl,
    /// MCP client callback hosts trusted without the consent screen, overriding
    /// the built-in list.
    pub mcp_allowed_redirect_hosts: McpAllowedRedirectHosts,

    /// Hide agent DM contexts from standalone lists. Enable only after all
    /// replicas use the independent for_warming lifecycle marker.
    #[macro_config_default(false)]
    pub hide_agent_dm_sessions: bool,
    /// Seconds a session's command worker waits for its next command before
    /// it releases the quiet session from memory and exits. Lowered only to
    /// exercise the release end to end.
    #[macro_config_default(900)]
    pub agent_session_idle_timeout_secs: u64,
    /// Backend feature flags, evaluated using the authenticated session owner.
    pub posthog_api_key: PosthogApiKey,
    /// Same regional origin as the frontend's PostHog project.
    pub posthog_host: PosthogHost,
    /// Pinned Deno executable. Unset hosts do not advertise code execution.
    pub deno_binary: Option<String>,
    /// Default-off quota admission and prospective usage counting.
    #[macro_config_default(ai_usage_core::AiUsageEnforcement::Disabled)]
    pub enable_ai_usage_enforcement: ai_usage_core::AiUsageEnforcement,
    /// Default-off settlement of usage past allowances. When enabled, counted
    /// usage recorded here asks the authentication service to settle; that
    /// service's own policy decides whether it does.
    #[macro_config_default(ai_billing_core::AiUsageBilling::Disabled)]
    pub enable_ai_usage_billing: ai_billing_core::AiUsageBilling,
    /// Required authentication service key or deployed Secrets Manager name.
    pub authentication_service_secret_key: LocalOrRemoteSecret<AuthenticationServiceSecretKey>,
    /// This service's internal gRPC certificate (see [`InternalRpcCertificate`]).
    pub internal_rpc_certificate: InternalRpcCertificate,
    /// Its private key.
    pub internal_rpc_private_key: InternalRpcPrivateKey,
    /// What the services it calls over internal gRPC are checked against.
    pub internal_rpc_ca_bundle: InternalRpcCaBundle,
    /// The free plan's hard monthly AI cap, in cents at provider cost.
    /// Mandatory; set in Doppler.
    pub ai_usage_free_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Premium seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Business seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_business_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Max seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_max_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// Markup on paid AI usage past the allowance, as a whole percent of
    /// provider cost. Mandatory; set in Doppler.
    pub ai_usage_overage_markup_percent: ai_billing_core::OverageMarkupPercent,
    /// The environment we are in.
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// Optional physical fleet selection; absence attaches no computer fleet.
    pub computers_fleet: Option<ComputerFleetKind>,
    /// Dev only: comma-separated Macro user ids that get computers without the
    /// PostHog flag. Refused in production.
    pub computers_rollout_allowlist: Option<String>,
    /// Dedicated OAuth encryption key; absent deployments keep Codex unavailable.
    pub codex_oauth_kms_key_id: CodexOauthKmsKeyId,
    /// Comma-separated Kafka bootstrap servers.
    pub kafka_brokers: KafkaBrokers,
    /// MacroDB connection string; `agent_sessions` lives here.
    pub database_url: DatabaseUrl,
    /// Shared Redis used for cross-replica command forwarding.
    pub redis_uri: RedisUri,
    /// KMS key for the public MCP OAuth broker's authorization codes.
    pub mcp_oauth_kms_key_id: McpOauthKmsKeyId,
    /// KMS key for agent browser proxy sign-ins (see
    /// [`AgentBrowserProxyKmsKeyId`]).
    pub agent_browser_proxy_kms_key_id: AgentBrowserProxyKmsKeyId,
    /// Base URL of the Daytona REST API.
    #[macro_config_default(String::from("https://app.daytona.io/api"))]
    pub daytona_api_url: String,
    /// API key the Daytona client authenticates with. Empty means the
    /// managed (sandbox-provisioning) path is unarmed: external sessions
    /// still work, and a managed spawn fails loudly at spawn time.
    #[macro_config_default(String::new())]
    pub daytona_api_key: String,
    /// Name of the prebuilt Daytona snapshot to create sandboxes from. The
    /// image is expected to be built and pushed as a snapshot out of band,
    /// keeping image builds off the first-prompt critical path.
    #[macro_config_default(String::from("macro-agent-harness"))]
    pub daytona_snapshot: String,
    /// Macro's Anthropic key, used only by the Anthropic gateway
    /// (`/anthropic`, `/brain/anthropic`). It never enters a sandbox or a
    /// computer: their runtimes call the gateway on a session token. Empty
    /// refuses every gateway call.
    #[macro_config_default(String::new())]
    pub anthropic_api_key: String,
    /// LiveKit project key for agent call speech.
    pub livekit_api_key: LivekitApiKey,
    /// LiveKit project secret for agent call speech.
    pub livekit_api_secret: LivekitApiSecret,
    /// Fireworks key for agent teammates' CAPTCHA model calls.
    pub firework_api_key: FireworkApiKey,
    /// OpenAI key for agent teammates' brains on OpenAI models.
    pub openai_api_key: OpenaiApiKey,
    /// Shared Gemini key for agent teammates' brains on Gemini 4 Hydrogen.
    pub google_generative_ai_api_key: GoogleGenerativeAiApiKey,
    /// CapSolver key for agent teammates' CAPTCHA solves.
    pub capsolver_api_key: CapsolverApiKey,
    /// The teammates control plane's operator key.
    pub teammates_operator_key: TeammatesOperatorKey,
    /// Opt-in for the Gemini 4 catalog, pending replay and billing readiness.
    #[macro_config_default(false)]
    pub enable_gemini_4_models: bool,
    /// Key for the catalog's dedicated Google Gemini client.
    pub google_gemini_frontier_api_key: GoogleGeminiFrontierApiKey,
    /// Run sandboxes on the local Docker daemon instead of Daytona.
    ///
    /// Default off: a deployed harness must keep using Daytona even if this
    /// binary is started with a copied local env file. `just run_local` sets
    /// it. Refused at boot unless `ENVIRONMENT=local`, because this path
    /// drives the host Docker daemon over a mounted socket.
    #[macro_config_default(false)]
    pub dev_dangerous_local_containers: bool,
    /// `docker`-compatible binary the local provider drives.
    #[macro_config_default(String::from("docker"))]
    pub local_container_docker_binary: String,
    /// Image the local provider creates sandboxes from.
    #[macro_config_default(String::from("macro-agent-harness:latest"))]
    pub local_container_image: String,
    /// Compose network local sandboxes join so this service can dial them.
    ///
    /// Required when `dev_dangerous_local_containers` is on: the harness is
    /// itself a container, so the address that works is one on a network both
    /// share. `just run_local` sets `{project}_services`.
    #[macro_config_default(String::new())]
    pub local_container_network: String,
    /// The bot this deployment answers for.
    ///
    /// Still configuration, because `@claude` and `@codex` are separate
    /// deployments of this same binary distinguished only by the bot they
    /// watch for, and those are user-owned bots with rows.
    ///
    /// Deliberately required, with no default. A default here would be the
    /// same silent-misconfiguration trap this binary already fell into once:
    /// a per-bot deployment that failed to set it would not fail, it would
    /// quietly become a second deployment of whatever the default was, split
    /// the shared consumer group with the real one, and answer half its
    /// mentions.
    pub harness_bot_id: Uuid,
    /// Model slug stamped onto sessions this deployment opens.
    #[macro_config_default(String::from("claude"))]
    pub harness_model: String,
    /// Harness slug stamped onto sessions this deployment opens.
    #[macro_config_default(String::from("opencode"))]
    pub harness_slug: String,
    /// Repository sessions run against, until it becomes per-request data.
    #[macro_config_default(String::from("https://github.com/macro-inc/macro"))]
    pub harness_repo_url: String,
    /// Provider-qualified model id stamped onto sessions the in-memory bot opens.
    #[macro_config_default(String::from("anthropic/claude-sonnet-5-5"))]
    pub inmem_model: String,
    /// Harness slug stamped onto sessions the in-memory bot opens.
    #[macro_config_default(String::from("macro-inmem"))]
    pub inmem_harness_slug: String,
    /// Key for internal service-to-service calls (the connection gateway).
    pub internal_api_key: String,
    /// Key required by document storage's internal endpoints.
    pub document_storage_service_auth_key: String,
    /// Port the control routes are served on.
    #[macro_config_default(8101)]
    pub port: u16,
    /// Directory holding agent teammates' bare repos: the EFS volume every
    /// replica mounts in AWS, a compose volume locally. Must exist.
    pub repo_storage_root: std::path::PathBuf,
    /// Pushes to an agent repo are refused once it reaches this size.
    pub max_repo_size_bytes: u64,
    /// Push budget per agent repo, shared by every replica.
    pub pushes_per_minute: u32,
    /// Port the sandbox-facing egress proxy is served on.
    ///
    /// The shared gateway forwards `/agent-harness-egress/*` to this listener.
    /// The egress router reads sandbox session tokens from `Authorization`.
    #[macro_config_default(8102)]
    pub egress_port: u16,
    /// Optional host-reachable egress origin for external runtimes in local stacks.
    pub external_egress_base_url: Option<String>,
    /// RSA key Macro API tokens are signed with.
    pub macro_api_token_private_secret_key: LocalOrRemoteSecret<MacroApiTokenPrivateSecretKey>,
    /// Issuer stamped into minted Macro API tokens.
    pub macro_api_token_issuer: MacroApiTokenIssuer,
    /// S3 bucket the Changes pane's patches are stored in, one object per
    /// capture under `agent-sessions/{session}/changes/`. Required: a
    /// harness that cannot store a patch cannot show a session's changes,
    /// and that is worth failing at boot rather than on the first capture.
    pub agent_session_changes_bucket: String,
    /// S3 bucket holding the teammate runtime release catalog and bundles
    /// under `agent-runtime-bundles/`. The release rollout pass reads release
    /// records from it and presigns bundle downloads for guests. Required in
    /// every environment: with no release channel rows nothing is read, but
    /// a harness that could not roll a channel out is worth failing at boot.
    pub teammate_runtime_bucket: String,
    /// S3 bucket of pull request patches, owned by document-storage-service and
    /// shared with it, so a session capture reuses the patch a pull request
    /// viewer stored for the same base and head.
    pub github_pull_request_patch_bucket: String,
    /// Client id of the GitHub App installation tokens are minted for.
    pub github_sync_app_client_id: String,
    /// PEM private key of that App.
    pub github_sync_app_pem_secret_key: LocalOrRemoteSecret<GithubSyncAppPemSecretKey>,
    /// Lets a team-scoped bot with no acting user own the sessions it creates.
    pub enable_non_user_owners: EnableNonUserOwners,
}

impl Config {
    /// Require an explicit opt-in and key in each deployed environment.
    pub(crate) fn gemini_4_api_key(&self) -> Option<&str> {
        if matches!(self.environment, Environment::Local) || !self.enable_gemini_4_models {
            return None;
        }
        self.google_gemini_frontier_api_key
            .value()
            .filter(|key| !key.trim().is_empty())
    }

    /// Whether Carbon's seeded rate is in effect, after the Developer API promotion.
    pub(crate) fn gemini_4_carbon_standard_rate_started(today: chrono::NaiveDate) -> bool {
        const START: chrono::NaiveDate =
            chrono::NaiveDate::from_ymd_opt(2026, 12, 1).expect("valid start date");
        today >= START
    }

    /// The AI pricing every billing component is composed with. Every value
    /// is validated when the configuration loads.
    pub fn ai_pricing(&self) -> ai_billing_core::AiPricing {
        ai_billing_core::AiPricing::new(
            ai_billing_core::PlanAllowances {
                free: self.ai_usage_free_included_allowance_cents,
                premium: self.ai_usage_included_allowance_cents,
                business: self.ai_usage_business_included_allowance_cents,
                max: self.ai_usage_max_included_allowance_cents,
            },
            self.ai_usage_overage_markup_percent,
        )
    }

    /// Resolve the optional key from Doppler or the deployment-injected environment.
    pub fn codex_oauth_kms_key_id(&self) -> Option<String> {
        self.codex_oauth_kms_key_id
            .value()
            .map(str::to_owned)
            .or_else(|| {
                CodexOauthKmsKeyId::new().and_then(|value| value.value().map(str::to_owned))
            })
            .filter(|value| !value.trim().is_empty())
    }

    /// How long a session's command worker waits for its next command before
    /// it releases the quiet session and exits. Shorter than
    /// [`MIN_AGENT_SESSION_IDLE_TIMEOUT_SECS`] is refused rather than
    /// clamped: a session could then release between any two of its commands
    /// and every prompt would rebuild it from the log.
    pub fn agent_session_idle_timeout(&self) -> anyhow::Result<std::time::Duration> {
        if self.agent_session_idle_timeout_secs < MIN_AGENT_SESSION_IDLE_TIMEOUT_SECS {
            anyhow::bail!(
                "AGENT_SESSION_IDLE_TIMEOUT_SECS must be at least \
                 {MIN_AGENT_SESSION_IDLE_TIMEOUT_SECS} seconds, got {}",
                self.agent_session_idle_timeout_secs
            );
        }
        Ok(std::time::Duration::from_secs(
            self.agent_session_idle_timeout_secs,
        ))
    }

    /// The parsed `ENABLE_NON_USER_OWNERS` gate. Missing is disabled.
    pub fn non_user_owners(&self) -> anyhow::Result<NonUserOwners> {
        NonUserOwners::from_config_value(self.enable_non_user_owners.value())
            .context("ENABLE_NON_USER_OWNERS must be `true` or `false`")
    }

    /// Where this host's settlement requests go: `client` while
    /// `ENABLE_AI_USAGE_BILLING` is true; nowhere otherwise.
    pub fn settlement_route<Billing>(
        &self,
        client: Billing,
    ) -> ai_billing_outbound::composition::SettlementRoute<Billing> {
        ai_billing_outbound::composition::SettlementRoute::from_policy(
            self.enable_ai_usage_billing,
            client,
        )
    }

    /// The authentication service's internal API, presenting this service's
    /// internal gRPC identity. Makes no request; build one per process and
    /// share it.
    pub fn auth_rpc_client(
        &self,
    ) -> anyhow::Result<authentication_service_rpc::client::AuthRpcClient> {
        authentication_service_rpc::client::AuthRpcClient::connect(
            &service_urls::AuthServiceRpcUrl::new()?,
            &service_urls::AuthServiceRpcIdentity::new()?,
            &self.internal_rpc_credentials(),
        )
        .context("failed to build the authentication service gRPC client")
    }

    /// The email service's internal API, presenting this service's internal
    /// gRPC identity. Makes no request; build one per process and share it.
    pub fn email_rpc_client(&self) -> anyhow::Result<email_service_rpc::client::EmailRpcClient> {
        email_service_rpc::client::EmailRpcClient::connect(
            &service_urls::EmailServiceRpcUrl::new()?,
            &service_urls::EmailServiceRpcIdentity::new()?,
            &self.internal_rpc_credentials(),
        )
        .context("failed to build the email service gRPC client")
    }

    /// This service's internal gRPC identity: its certificate, its key and
    /// the CA bundle the services it calls chain to.
    fn internal_rpc_credentials(
        &self,
    ) -> authentication_service_rpc::client::InternalRpcCredentials {
        authentication_service_rpc::client::InternalRpcCredentials {
            certificate_pem: self.internal_rpc_certificate.as_ref().to_owned(),
            private_key_pem: self.internal_rpc_private_key.0.clone(),
            ca_bundle_pem: self.internal_rpc_ca_bundle.as_ref().to_owned(),
        }
    }

    /// Load the configuration from the environment.
    pub fn from_env() -> anyhow::Result<Self> {
        let enforcement = ai_usage_outbound::config::load_ai_usage_enforcement()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let billing = ai_billing_outbound::config::load_ai_usage_billing()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let mut config = macro_config::ConfigLoader::load::<Config>()
            .context("failed to load agent harness service config")?;
        config.enable_ai_usage_enforcement = enforcement;
        config.enable_ai_usage_billing = billing;
        Ok(config)
    }
}

macro_env_var::env_vars! {
    /// Public MCP OAuth configuration.
    pub struct FusionauthBaseUrl;
    /// Public MCP OAuth configuration.
    pub struct FusionauthClientId;
    /// Public MCP OAuth configuration.
    pub struct FusionauthApiKeySecretKey;
    /// Public MCP OAuth configuration.
    pub struct FusionauthClientSecretKey;
    /// Public MCP OAuth configuration.
    pub struct GoogleClientId;
    /// Public MCP OAuth configuration.
    pub struct GoogleClientSecretKey;
    /// OpenAI domain verification token for the ChatGPT Apps Directory,
    /// served at `/.well-known/openai-apps-challenge`.
    pub struct OpenaiDomainVerificationToken;
}
macro_env_var::maybe_env_vars! {
    /// Optional public MCP OAuth configuration.
    pub struct FusionauthPublicUrl;
    /// Optional public MCP OAuth configuration.
    pub struct McpAllowedRedirectHosts;
}

/// Explicit selection shared by startup and Doppler validation.
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputerFleetKind {
    /// Firecracker hosts, one per `hosted_runtime_host` row with a connection.
    Firecracker,
    /// The local Docker daemon; local stacks only.
    Docker,
    /// Retired: Incus hosts are gone. A control plane still configured for
    /// them attaches no fleet, as with `COMPUTERS_FLEET` unset.
    // TODO: remove once COMPUTERS_FLEET=incus and the COMPUTERS_INCUS_* keys
    // are deleted from Doppler dev/prd.
    Incus,
}

/// Required settings for the selected fleet; unselected groups are not loaded.
pub enum ComputerFleetConfig {
    Firecracker(FirecrackerFleetSettings),
    Docker(DockerFleetSettings),
}

/// Required Firecracker fleet configuration; each host's address and pinned
/// certificate are on its `hosted_runtime_host` row.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct FirecrackerFleetSettings {
    pub computers_control_plane_id: String,
    pub computers_firecracker_client_cert: String,
    pub computers_firecracker_client_key: String,
}

impl FirecrackerFleetSettings {
    pub fn validate(&self) -> macro_config::MacroConfigResult<()> {
        for (name, value) in [
            (
                "COMPUTERS_CONTROL_PLANE_ID",
                self.computers_control_plane_id.as_str(),
            ),
            (
                "COMPUTERS_FIRECRACKER_CLIENT_CERT",
                self.computers_firecracker_client_cert.as_str(),
            ),
            (
                "COMPUTERS_FIRECRACKER_CLIENT_KEY",
                self.computers_firecracker_client_key.as_str(),
            ),
        ] {
            if value.trim().is_empty() {
                return Err(macro_config::MacroConfigError::MissingRequiredValue(name));
            }
        }
        Ok(())
    }
}

impl Config {
    /// Agent teammates' CAPTCHA solving needs both keys. The env var check
    /// only asks that they are present; a blank one fails startup and the
    /// Doppler check here, so solving can never be off.
    pub fn validate_captcha_keys(&self) -> macro_config::MacroConfigResult<()> {
        let keys = [
            ("CAPSOLVER_API_KEY", self.capsolver_api_key.as_ref()),
            ("FIREWORK_API_KEY", self.firework_api_key.as_ref()),
        ];
        for (name, key) in keys {
            if key.trim().is_empty() {
                return Err(macro_config::MacroConfigError::Deserialize(format!(
                    "{name} is blank; agent teammates' CAPTCHA solving needs it"
                )));
            }
        }
        Ok(())
    }

    /// Docker fleets are local infrastructure, never a deployed fallback.
    pub fn validate_fleet_selection(&self) -> macro_config::MacroConfigResult<()> {
        if matches!(self.computers_fleet, Some(ComputerFleetKind::Docker))
            && !matches!(self.environment, Environment::Local)
        {
            return Err(macro_config::MacroConfigError::Deserialize(
                "COMPUTERS_FLEET=docker is only available in local environments".to_owned(),
            ));
        }
        Ok(())
    }

    /// The computers rollout allowlist; refused in production.
    pub fn computer_rollout_allowlist(
        &self,
    ) -> macro_config::MacroConfigResult<hosted_runtimes_core::rollout::RolloutAllowlist> {
        hosted_runtimes_outbound::rollout_allowlist::configured(
            self.computers_rollout_allowlist.as_deref(),
            self.environment,
        )
        .map_err(|error| macro_config::MacroConfigError::Deserialize(error.to_string()))
    }

    /// Load only the required settings for the explicitly selected fleet.
    pub fn computer_fleet(&self) -> macro_config::MacroConfigResult<Option<ComputerFleetConfig>> {
        self.validate_fleet_selection()?;
        match self.computers_fleet {
            Some(ComputerFleetKind::Firecracker) => {
                let settings: FirecrackerFleetSettings = macro_config::load()?;
                settings.validate()?;
                Ok(Some(ComputerFleetConfig::Firecracker(settings)))
            }
            Some(ComputerFleetKind::Incus) => {
                tracing::error!("COMPUTERS_FLEET=incus is retired; no computer fleet is attached");
                Ok(None)
            }
            Some(ComputerFleetKind::Docker) => {
                let settings: DockerFleetSettings = macro_config::load()?;
                settings.validate()?;
                Ok(Some(ComputerFleetConfig::Docker(settings)))
            }
            None => Ok(None),
        }
    }
}

/// Required Docker fleet configuration.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct DockerFleetSettings {
    pub computers_control_plane_id: String,
    pub computers_host_name: String,
    pub computers_image: String,
    pub computers_agent_image: String,
    pub computers_docker_network: String,
    pub computers_docker_enrollment_dir: String,
    pub computers_docker_memory_gb: u32,
}

impl DockerFleetSettings {
    pub fn validate(&self) -> macro_config::MacroConfigResult<()> {
        for (name, value) in [
            (
                "COMPUTERS_CONTROL_PLANE_ID",
                self.computers_control_plane_id.as_str(),
            ),
            ("COMPUTERS_HOST_NAME", self.computers_host_name.as_str()),
            ("COMPUTERS_IMAGE", self.computers_image.as_str()),
            ("COMPUTERS_AGENT_IMAGE", self.computers_agent_image.as_str()),
            (
                "COMPUTERS_DOCKER_NETWORK",
                self.computers_docker_network.as_str(),
            ),
            (
                "COMPUTERS_DOCKER_ENROLLMENT_DIR",
                self.computers_docker_enrollment_dir.as_str(),
            ),
        ] {
            if value.trim().is_empty() {
                return Err(macro_config::MacroConfigError::MissingRequiredValue(name));
            }
        }
        Ok(())
    }
}
