//! Unified local-target binding and safety guardrails for `seed_cli`.
//!
//! `seed_cli` only targets local development stacks (and `@macro-test.com`
//! Gmail test accounts in its separate `gmail` runtime). All URL, environment,
//! and scenario opt-in validation lives here as pure functions so every
//! database- or service-mutating subcommand enforces the same boundary.

use std::fmt;
use std::str::FromStr;

use macro_env::Environment;
use macro_user_id::email::EmailStr;
use thiserror::Error;
use url::{Host, Url};

/// Hard safety line for the separate Gmail runtime: only dedicated test accounts.
pub const GMAIL_TEST_DOMAIN: &str = "@macro-test.com";

/// Default HTTPS reverse-proxy port used when rendering local persona login links.
pub const DEFAULT_PROXY_PORT: u16 = 8090;

/// Extra environment opt-in required by destructive scenario commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioGuard {
    /// No extra scenario env opt-in required (local target URL checks still apply).
    None,
    /// Requires `LOCAL_SEED=true` (scenario `apply` and `reset`).
    LocalSeed,
    /// Requires `LOCAL_E2E_SEED=true` (scenario `local-e2e-smoke`).
    LocalE2eSeed,
}

/// Raw stack configuration inputs collected once at CLI startup.
#[derive(Debug, Clone)]
pub struct RawStackConfig {
    /// Optional `ENVIRONMENT` value; when set it must resolve to `local`.
    pub environment: Option<String>,
    /// Required `DATABASE_URL`.
    pub database_url: String,
    /// Required `FUSIONAUTH_BASE_URL`.
    pub fusionauth_base_url: String,
    /// Required `LOCAL_AWS_URL` (prevents silent fallback to real AWS S3).
    pub local_aws_url: Option<String>,
    /// Optional `SYNC_SERVICE_URL`.
    pub sync_service_url: Option<String>,
    /// Optional `LEXICAL_SERVICE_URL`.
    pub lexical_service_url: Option<String>,
    /// Optional `PROXY_PORT`.
    pub proxy_port: Option<String>,
    /// Optional `LOCAL_SEED` opt-in flag.
    pub local_seed: Option<String>,
    /// Optional `LOCAL_E2E_SEED` opt-in flag.
    pub local_e2e_seed: Option<String>,
}

/// Validated, normalized local stack endpoints.
#[derive(Debug, Clone)]
pub struct ResolvedStackTarget {
    /// Verified local PostgreSQL URL (docker host `postgres` normalized to `localhost`).
    pub database_url: Url,
    /// Verified local FusionAuth base URL (docker host `fusionauth` normalized to `localhost`).
    pub fusionauth_base_url: Url,
    /// Verified LocalStack S3 URL (docker host `localstack` normalized to `localhost`).
    pub local_aws_url: Url,
    /// Verified local sync-service URL when configured.
    pub sync_service_url: Option<Url>,
    /// Verified local lexical-service URL when configured.
    pub lexical_service_url: Option<Url>,
    /// Validated reverse-proxy port for printed local persona links.
    pub proxy_port: u16,
}

impl ResolvedStackTarget {
    /// Credential-free database label safe for prompts and logs.
    pub fn database_label(&self) -> String {
        let host = self.database_url.host_str().unwrap_or("localhost");
        let port = self.database_url.port().unwrap_or(5432);
        let database = self.database_url.path().trim_start_matches('/');
        format!(
            "postgres://{}@{host}:{port}/{database}",
            self.database_url.username()
        )
    }

    /// Credential-free summary of resolved local stack endpoints for confirmation prompts.
    pub fn target_summary(&self) -> String {
        format!(
            "db={} fusionauth={} s3={}",
            self.database_label(),
            origin_label(&self.fusionauth_base_url),
            origin_label(&self.local_aws_url),
        )
    }
}

/// Safety refusal returned before connecting to or mutating any target.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TargetRefusal {
    /// `ENVIRONMENT` was set to a non-local value (for example `dev` or `prod`).
    #[error(
        "refusing to run seed_cli with ENVIRONMENT={value:?}; only local environments are supported"
    )]
    NonLocalEnvironment {
        /// The rejected raw environment string.
        value: String,
    },

    /// A scenario command lacked its explicit local opt-in variable.
    #[error("refusing to run {action} without {var}=true")]
    MissingOptIn {
        /// Name of the required environment variable.
        var: &'static str,
        /// Human description of the gated action.
        action: &'static str,
    },

    /// `LOCAL_AWS_URL` was absent, which would cause AWS SDK calls to target real AWS S3.
    #[error(
        "refusing to run seed_cli without LOCAL_AWS_URL set to a local LocalStack endpoint (refusing to fall back to real AWS S3)"
    )]
    MissingLocalAwsUrl,

    /// A URL failed to parse or used an unsupported scheme.
    #[error("refusing invalid {var}: {reason}")]
    InvalidUrl {
        /// Environment variable or flag name.
        var: &'static str,
        /// Reason the URL was rejected (never includes credentials).
        reason: String,
    },

    /// `DATABASE_URL` did not point to the expected local MacroDB instance.
    #[error(
        "refusing to target DATABASE_URL host={host:?} user={username:?} database={database:?}; expected a local database postgres://user:...@(localhost|127.0.0.1|::1|postgres):<port>/macrodb"
    )]
    NonLocalDatabase {
        /// Parsed host component.
        host: String,
        /// Parsed database username.
        username: String,
        /// Parsed database name.
        database: String,
    },

    /// A service URL pointed outside local loopback / compose hosts.
    #[error(
        "refusing to target non-local {var} host={host:?}; expected localhost, 127.0.0.1, ::1, or local compose host"
    )]
    NonLocalServiceUrl {
        /// Environment variable or flag name.
        var: &'static str,
        /// Rejected host component.
        host: String,
    },

    /// `PROXY_PORT` could not be parsed as a valid TCP port.
    #[error("refusing invalid PROXY_PORT={value:?}; expected a valid TCP port (1-65535)")]
    InvalidProxyPort {
        /// Rejected raw port value.
        value: String,
    },

    /// Gmail account was not in the dedicated `@macro-test.com` domain.
    #[error("refusing to touch {account}: only {GMAIL_TEST_DOMAIN} test accounts are allowed")]
    NonTestGmailAccount {
        /// Rejected email address.
        account: String,
    },
}

/// A validated `@macro-test.com` Gmail test account parsed at the CLI boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmailTestAccount(String);

impl GmailTestAccount {
    /// Return the validated email address as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for GmailTestAccount {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for GmailTestAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for GmailTestAccount {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let email = EmailStr::try_from(raw.to_owned())
            .map_err(|_| format!("invalid email address: {raw}"))?;
        if !email.0.as_ref().ends_with(GMAIL_TEST_DOMAIN) {
            return Err(TargetRefusal::NonTestGmailAccount {
                account: raw.to_owned(),
            }
            .to_string());
        }
        Ok(Self(email.0.as_ref().to_owned()))
    }
}

/// Validate and resolve all local stack configuration before connecting to any service.
pub fn resolve_stack_target(
    raw: &RawStackConfig,
    guard: ScenarioGuard,
) -> Result<ResolvedStackTarget, TargetRefusal> {
    validate_local_environment(raw.environment.as_deref())?;
    validate_scenario_guard(
        guard,
        raw.local_seed.as_deref(),
        raw.local_e2e_seed.as_deref(),
    )?;

    let database_url = resolve_local_database_url(&raw.database_url)?;
    let fusionauth_base_url = resolve_local_service_url(
        "FUSIONAUTH_BASE_URL",
        &raw.fusionauth_base_url,
        &["fusionauth"],
    )?;
    let local_aws_raw = raw
        .local_aws_url
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or(TargetRefusal::MissingLocalAwsUrl)?;
    let local_aws_url = resolve_local_service_url("LOCAL_AWS_URL", local_aws_raw, &["localstack"])?;

    let sync_service_url = raw
        .sync_service_url
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            resolve_local_service_url("SYNC_SERVICE_URL", value, &["sync-service", "proxy"])
        })
        .transpose()?;
    let lexical_service_url = raw
        .lexical_service_url
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            resolve_local_service_url("LEXICAL_SERVICE_URL", value, &["lexical-service", "proxy"])
        })
        .transpose()?;

    let proxy_port = match raw.proxy_port.as_deref().filter(|v| !v.trim().is_empty()) {
        Some(value) => match value.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                return Err(TargetRefusal::InvalidProxyPort {
                    value: value.to_owned(),
                });
            }
        },
        None => DEFAULT_PROXY_PORT,
    };

    Ok(ResolvedStackTarget {
        database_url,
        fusionauth_base_url,
        local_aws_url,
        sync_service_url,
        lexical_service_url,
        proxy_port,
    })
}

/// Reject any `ENVIRONMENT` value other than unset or `local`.
pub fn validate_local_environment(raw: Option<&str>) -> Result<(), TargetRefusal> {
    let Some(value) = raw.filter(|value| !value.trim().is_empty()) else {
        return Ok(());
    };
    match Environment::from_str(value) {
        Ok(Environment::Local) => Ok(()),
        _ => Err(TargetRefusal::NonLocalEnvironment {
            value: value.to_owned(),
        }),
    }
}

/// Enforce the explicit local opt-in env vars for destructive scenario commands.
pub fn validate_scenario_guard(
    guard: ScenarioGuard,
    local_seed: Option<&str>,
    local_e2e_seed: Option<&str>,
) -> Result<(), TargetRefusal> {
    match guard {
        ScenarioGuard::None => Ok(()),
        ScenarioGuard::LocalSeed => {
            if local_seed == Some("true") {
                Ok(())
            } else {
                Err(TargetRefusal::MissingOptIn {
                    var: "LOCAL_SEED",
                    action: "scenario seeding",
                })
            }
        }
        ScenarioGuard::LocalE2eSeed => {
            if local_e2e_seed == Some("true") {
                Ok(())
            } else {
                Err(TargetRefusal::MissingOptIn {
                    var: "LOCAL_E2E_SEED",
                    action: "destructive local-e2e-smoke seed",
                })
            }
        }
    }
}

/// Validate that `DATABASE_URL` points to the local MacroDB instance and normalize
/// the compose service host `postgres` to `localhost`.
pub fn resolve_local_database_url(raw: &str) -> Result<Url, TargetRefusal> {
    let mut parsed = Url::parse(raw).map_err(|_| TargetRefusal::InvalidUrl {
        var: "DATABASE_URL",
        reason: "must be a valid PostgreSQL URL".to_owned(),
    })?;
    if !matches!(parsed.scheme(), "postgres" | "postgresql") {
        return Err(TargetRefusal::InvalidUrl {
            var: "DATABASE_URL",
            reason: format!("unsupported scheme {:?}", parsed.scheme()),
        });
    }

    if parsed.fragment().is_some() {
        return Err(TargetRefusal::InvalidUrl {
            var: "DATABASE_URL",
            reason: "URL fragments are not supported".to_owned(),
        });
    }

    // SQLx honors libpq query parameters (e.g. `?host=`, `?dbname=`, `?user=`)
    // that override the URL authority after URL parsing. Reject any parameter
    // that could redirect the connection away from the validated local target,
    // while keeping harmless options such as `sslmode` or `application_name`.
    for (key, _) in parsed.query_pairs() {
        let lower = key.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host"
                | "hostaddr"
                | "dbname"
                | "database"
                | "user"
                | "port"
                | "service"
                | "passfile"
                | "pgpassfile"
                | "target_session_attrs"
        ) {
            return Err(TargetRefusal::InvalidUrl {
                var: "DATABASE_URL",
                reason: format!("target-overriding query parameter {key:?} is not allowed"),
            });
        }
    }

    let is_local_host = is_local_or_docker_host(parsed.host(), &["postgres"]);
    let username = parsed.username().to_owned();
    let database = parsed.path().trim_start_matches('/').to_owned();
    let is_local_db = username == "user" && database == "macrodb";

    if !(is_local_host && is_local_db) {
        return Err(TargetRefusal::NonLocalDatabase {
            host: parsed.host_str().unwrap_or_default().to_owned(),
            username,
            database,
        });
    }

    if matches!(parsed.host(), Some(Host::Domain("postgres"))) {
        parsed
            .set_host(Some("localhost"))
            .map_err(|_| TargetRefusal::InvalidUrl {
                var: "DATABASE_URL",
                reason: "could not normalize compose host to localhost".to_owned(),
            })?;
    }

    Ok(parsed)
}

/// Validate that a service URL uses `http`/`https` on a local loopback or allowed
/// docker-compose host, normalizing compose hosts to `localhost` for host-side runs.
pub fn resolve_local_service_url(
    var: &'static str,
    raw: &str,
    allowed_docker_hosts: &[&str],
) -> Result<Url, TargetRefusal> {
    let mut parsed = Url::parse(raw).map_err(|_| TargetRefusal::InvalidUrl {
        var,
        reason: "must be a valid HTTP(S) URL".to_owned(),
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(TargetRefusal::InvalidUrl {
            var,
            reason: format!("unsupported scheme {:?}", parsed.scheme()),
        });
    }

    if !is_local_or_docker_host(parsed.host(), allowed_docker_hosts) {
        return Err(TargetRefusal::NonLocalServiceUrl {
            var,
            host: parsed.host_str().unwrap_or_default().to_owned(),
        });
    }

    if let Some(Host::Domain(domain)) = parsed.host()
        && allowed_docker_hosts.contains(&domain)
    {
        parsed
            .set_host(Some("localhost"))
            .map_err(|_| TargetRefusal::InvalidUrl {
                var,
                reason: "could not normalize compose host to localhost".to_owned(),
            })?;
    }

    Ok(parsed)
}

/// Validate a `gmail forward --target` URL at the CLI boundary.
///
/// Unlike host-side stack URLs, `email-service` is preserved verbatim because
/// `gmail forward` can run inside the local docker-compose network.
pub fn parse_local_webhook_url(raw: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw).map_err(|err| format!("invalid webhook URL: {err}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "unsupported webhook URL scheme {:?}; expected http or https",
            parsed.scheme()
        ));
    }
    if !is_local_or_docker_host(parsed.host(), &["email-service"]) {
        return Err(TargetRefusal::NonLocalServiceUrl {
            var: "--target",
            host: parsed.host_str().unwrap_or_default().to_owned(),
        }
        .to_string());
    }
    Ok(parsed)
}

fn is_local_or_docker_host(host: Option<Host<&str>>, allowed_docker_hosts: &[&str]) -> bool {
    match host {
        Some(Host::Domain("localhost")) => true,
        Some(Host::Domain(domain)) => {
            if allowed_docker_hosts.contains(&domain) {
                return true;
            }
            // Non-special URL schemes such as `postgres://` keep IP literals as
            // opaque domains rather than `Host::Ipv4` / `Host::Ipv6`.
            let bare = domain
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(domain);
            bare.parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn origin_label(url: &Url) -> String {
    let scheme = url.scheme();
    let host = url.host_str().unwrap_or("localhost");
    match url.port() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn valid_local_raw_config() -> RawStackConfig {
        RawStackConfig {
            environment: Some("local".to_owned()),
            database_url: "postgres://user:supersecret@localhost:5432/macrodb".to_owned(),
            fusionauth_base_url: "http://localhost:9011".to_owned(),
            local_aws_url: Some("http://localhost:4566".to_owned()),
            sync_service_url: Some("http://localhost:8787".to_owned()),
            lexical_service_url: Some("http://localhost:8096".to_owned()),
            proxy_port: Some("8090".to_owned()),
            local_seed: Some("true".to_owned()),
            local_e2e_seed: Some("true".to_owned()),
        }
    }

    #[test]
    fn resolve_stack_target_accepts_valid_local_and_normalizes_docker_hosts() {
        let mut raw = valid_local_raw_config();
        raw.database_url = "postgres://user:password@postgres:25432/macrodb".to_owned();
        raw.fusionauth_base_url = "http://fusionauth:9011".to_owned();
        raw.local_aws_url = Some("http://localstack:4566".to_owned());
        raw.sync_service_url = Some("http://sync-service:8787".to_owned());
        raw.lexical_service_url = Some("http://lexical-service:8096".to_owned());
        raw.proxy_port = Some("50009".to_owned());

        let resolved = resolve_stack_target(&raw, ScenarioGuard::LocalSeed).unwrap();
        assert_eq!(resolved.database_url.host_str(), Some("localhost"));
        assert_eq!(resolved.database_url.port(), Some(25432));
        assert_eq!(resolved.fusionauth_base_url.host_str(), Some("localhost"));
        assert_eq!(resolved.fusionauth_base_url.port(), Some(9011));
        assert_eq!(resolved.local_aws_url.host_str(), Some("localhost"));
        assert_eq!(
            resolved
                .sync_service_url
                .as_ref()
                .and_then(|url| url.host_str()),
            Some("localhost")
        );
        assert_eq!(
            resolved
                .lexical_service_url
                .as_ref()
                .and_then(|url| url.host_str()),
            Some("localhost")
        );
        assert_eq!(resolved.proxy_port, 50009);
    }

    #[test]
    fn resolve_local_database_url_accepts_loopback_and_compose_hosts() {
        for url in [
            "postgres://user:password@localhost:5432/macrodb",
            "postgres://user:password@localhost:5432/macrodb?sslmode=disable",
            "postgresql://user:password@localhost:31000/macrodb",
            "postgres://user:password@127.0.0.1:5432/macrodb",
            "postgres://user:password@[::1]:5432/macrodb",
            "postgres://user:password@postgres:5432/macrodb",
        ] {
            resolve_local_database_url(url)
                .unwrap_or_else(|err| panic!("expected ok for {url}: {err}"));
        }
    }

    #[test]
    fn resolve_local_database_url_rejects_prod_dev_wrong_user_and_wrong_db() {
        for bad in [
            "postgres://macrouser:secret@macro-db-prod.example.com:5432/macrodb",
            "postgres://macrouser:secret@macro-db-dev.example.com:5432/macrodb",
            "postgres://user:secret@macro-db-prod.example.com:5432/macrodb",
            "postgres://macrouser:secret@localhost:5432/macrodb",
            "postgres://user:secret@localhost:5432/production",
            "postgres://user:secret@localhost:5432/macrodb?host=remote.example.com",
            "postgres://user:secret@localhost:5432/macrodb?HOST=remote.example.com",
            "postgres://user:secret@localhost:5432/macrodb?hostaddr=10.0.0.1",
            "postgres://user:secret@localhost:5432/macrodb?dbname=production",
            "postgres://user:secret@localhost:5432/macrodb?user=macrouser",
            "postgres://user:secret@localhost:5432/macrodb?port=6432",
            "postgres://user:secret@localhost:5432/macrodb?service=prod",
            "postgres://user:secret@localhost:5432/macrodb#frag",
            "mysql://user:secret@localhost:3306/macrodb",
            "not-a-url",
        ] {
            let err = resolve_local_database_url(bad).unwrap_err();
            assert!(
                !err.to_string().contains("secret"),
                "error must never expose database password: {err}"
            );
        }
    }

    #[test]
    fn target_summary_and_database_label_never_expose_password() {
        let raw = valid_local_raw_config();
        let resolved = resolve_stack_target(&raw, ScenarioGuard::None).unwrap();

        assert!(!resolved.database_label().contains("supersecret"));
        assert!(!resolved.target_summary().contains("supersecret"));
        assert_eq!(
            resolved.database_label(),
            "postgres://user@localhost:5432/macrodb"
        );
        assert!(resolved.target_summary().contains("http://localhost:9011"));
        assert!(resolved.target_summary().contains("http://localhost:4566"));
    }

    #[test]
    fn resolve_stack_target_rejects_non_local_environment() {
        for env in ["prod", "dev", "staging"] {
            let mut raw = valid_local_raw_config();
            raw.environment = Some(env.to_owned());
            assert_eq!(
                resolve_stack_target(&raw, ScenarioGuard::None).unwrap_err(),
                TargetRefusal::NonLocalEnvironment {
                    value: env.to_owned()
                }
            );
        }
    }

    #[test]
    fn resolve_stack_target_allows_unset_environment_when_urls_are_local() {
        let mut raw = valid_local_raw_config();
        raw.environment = None;
        raw.local_seed = None;
        raw.local_e2e_seed = None;

        assert!(resolve_stack_target(&raw, ScenarioGuard::None).is_ok());
    }

    #[test]
    fn resolve_stack_target_enforces_scenario_opt_ins() {
        let mut raw = valid_local_raw_config();
        raw.local_seed = None;
        assert_eq!(
            resolve_stack_target(&raw, ScenarioGuard::LocalSeed).unwrap_err(),
            TargetRefusal::MissingOptIn {
                var: "LOCAL_SEED",
                action: "scenario seeding"
            }
        );

        let mut raw = valid_local_raw_config();
        raw.local_e2e_seed = Some("false".to_owned());
        assert_eq!(
            resolve_stack_target(&raw, ScenarioGuard::LocalE2eSeed).unwrap_err(),
            TargetRefusal::MissingOptIn {
                var: "LOCAL_E2E_SEED",
                action: "destructive local-e2e-smoke seed"
            }
        );
    }

    #[test]
    fn resolve_stack_target_rejects_missing_or_non_local_service_urls_for_all_commands() {
        // Missing LOCAL_AWS_URL must refuse rather than silently falling back to real AWS S3.
        let mut missing_aws = valid_local_raw_config();
        missing_aws.local_aws_url = None;
        assert_eq!(
            resolve_stack_target(&missing_aws, ScenarioGuard::None).unwrap_err(),
            TargetRefusal::MissingLocalAwsUrl
        );

        // Non-local AWS URL refused.
        let mut real_aws = valid_local_raw_config();
        real_aws.local_aws_url = Some("https://s3.us-east-1.amazonaws.com".to_owned());
        assert!(matches!(
            resolve_stack_target(&real_aws, ScenarioGuard::None),
            Err(TargetRefusal::NonLocalServiceUrl {
                var: "LOCAL_AWS_URL",
                ..
            })
        ));

        // Non-local FusionAuth URL refused (applies to `user create`, `user bulk-create`, etc.).
        let mut prod_auth = valid_local_raw_config();
        prod_auth.fusionauth_base_url = "https://auth.example.com".to_owned();
        assert!(matches!(
            resolve_stack_target(&prod_auth, ScenarioGuard::None),
            Err(TargetRefusal::NonLocalServiceUrl {
                var: "FUSIONAUTH_BASE_URL",
                ..
            })
        ));

        // Non-local Sync / Lexical URLs refused.
        let mut prod_sync = valid_local_raw_config();
        prod_sync.sync_service_url = Some("https://sync.example.com".to_owned());
        assert!(matches!(
            resolve_stack_target(&prod_sync, ScenarioGuard::None),
            Err(TargetRefusal::NonLocalServiceUrl {
                var: "SYNC_SERVICE_URL",
                ..
            })
        ));

        let mut prod_lexical = valid_local_raw_config();
        prod_lexical.lexical_service_url = Some("https://lexical.dev.example.com".to_owned());
        assert!(matches!(
            resolve_stack_target(&prod_lexical, ScenarioGuard::None),
            Err(TargetRefusal::NonLocalServiceUrl {
                var: "LEXICAL_SERVICE_URL",
                ..
            })
        ));
    }

    #[test]
    fn resolve_stack_target_validates_proxy_port() {
        let mut raw = valid_local_raw_config();
        raw.proxy_port = None;
        assert_eq!(
            resolve_stack_target(&raw, ScenarioGuard::None)
                .unwrap()
                .proxy_port,
            DEFAULT_PROXY_PORT
        );

        raw.proxy_port = Some("0".to_owned());
        assert!(matches!(
            resolve_stack_target(&raw, ScenarioGuard::None),
            Err(TargetRefusal::InvalidProxyPort { .. })
        ));

        raw.proxy_port = Some("not-a-port".to_owned());
        assert!(matches!(
            resolve_stack_target(&raw, ScenarioGuard::None),
            Err(TargetRefusal::InvalidProxyPort { .. })
        ));
    }

    #[test]
    fn gmail_test_account_allows_only_macro_test_domain() {
        let valid = format!("fixture-10k{GMAIL_TEST_DOMAIN}");
        let account = GmailTestAccount::from_str(&valid).unwrap();
        assert_eq!(account.as_str(), valid);

        assert!(GmailTestAccount::from_str("alice@example.com").is_err());
        assert!(GmailTestAccount::from_str("bob@example.org").is_err());
        assert!(GmailTestAccount::from_str("not-an-email").is_err());
    }

    #[test]
    fn gmail_webhook_url_accepts_local_and_compose_and_rejects_remote() {
        assert_eq!(
            parse_local_webhook_url("https://localhost:8090/email/gmail/webhook")
                .unwrap()
                .host_str(),
            Some("localhost")
        );
        assert_eq!(
            parse_local_webhook_url("http://email-service:8080/gmail/webhook")
                .unwrap()
                .host_str(),
            Some("email-service")
        );
        assert_eq!(
            parse_local_webhook_url("https://127.0.0.1:50009/email/gmail/webhook")
                .unwrap()
                .host_str(),
            Some("127.0.0.1")
        );

        assert!(parse_local_webhook_url("https://email.example.com/gmail/webhook").is_err());
        assert!(parse_local_webhook_url("ftp://localhost:8090/webhook").is_err());
        assert!(parse_local_webhook_url("not-a-url").is_err());
    }
}
