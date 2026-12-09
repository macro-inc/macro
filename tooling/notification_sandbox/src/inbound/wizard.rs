//! Interactive wizard fallback and non-TTY configuration resolution.

use std::{
    fmt,
    io::{BufRead, Write},
    num::NonZeroUsize,
};

use inquire::InquireError;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};

use crate::{
    core::{
        config::{
            DEFAULT_DIGEST_WINDOW_MINUTES, DEFAULT_NUM_ENDPOINTS, DEFAULT_ONLINE_THRESHOLD_MINUTES,
            DEFAULT_RECIPIENT_EMAIL, RealSnsConfirmationTarget, SandboxConfig, SandboxSnsConfig,
            SnsModeKind, minutes_to_duration,
        },
        target::{
            DEFAULT_DATABASE_URL, DEFAULT_REDIS_URI, SigningSecret, SnsEndpointArn, TargetRefusal,
            ValidatedPostgresTarget, ValidatedRedisTarget, parse_local_postgres_url,
            parse_local_redis_url,
        },
    },
    inbound::{
        cli::{Cli, SnsModeArg, parse_recipient_email},
        confirm::confirm_real_sns,
    },
};

/// Outcome of resolving CLI flags, env defaults, and interactive wizard inputs.
#[derive(Debug)]
pub(crate) enum ConfigResolutionError {
    /// Policy, target safety, or confirmation refusal (exit code 3).
    Refused(TargetRefusal),
    /// Operator pressed Ctrl-C or Esc during an interactive prompt (exit code 0).
    Cancelled,
    /// Missing required flags in non-TTY mode or other operational error (exit code 1).
    Operational(Report),
}

impl From<TargetRefusal> for ConfigResolutionError {
    fn from(refusal: TargetRefusal) -> Self {
        Self::Refused(refusal)
    }
}

#[derive(Clone, Copy)]
enum WizardSnsChoice {
    Mock,
    Real,
}

impl fmt::Display for WizardSnsChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mock => f.write_str("Mock (interactive)"),
            Self::Real => f.write_str("Real (AWS)"),
        }
    }
}

/// Resolve and validate all sandbox configuration before connecting to any service.
pub(crate) fn resolve_sandbox_config(
    cli: &Cli,
    env_database_url: Option<&str>,
    env_redis_uri: Option<&str>,
    signing_secret: SigningSecret,
    interactive: bool,
    input: impl BufRead,
    diagnostics: &mut impl Write,
) -> Result<SandboxConfig, ConfigResolutionError> {
    cli.validate_flags()?;

    let database =
        resolve_postgres_target(cli.database_url.as_deref(), env_database_url, interactive)?;
    let redis = resolve_redis_target(cli.redis_uri.as_deref(), env_redis_uri, interactive)?;

    // Fail closed with exit code 3 on non-TTY real SNS before reporting missing optional flags.
    if cli.sns_mode == Some(SnsModeArg::Real) && !cli.yes && !interactive {
        let target = RealSnsConfirmationTarget {
            recipient: cli.recipient_email.clone(),
            endpoint_arns: cli.endpoint_arn.clone(),
        };
        confirm_real_sns(false, false, input, diagnostics, &target)?;
        return Err(ConfigResolutionError::Refused(
            TargetRefusal::RealSnsNotConfirmed,
        ));
    }

    let (digest_minutes, online_minutes, is_blocked, num_endpoints, recipient, sns) = if interactive
    {
        resolve_interactive(cli)?
    } else {
        resolve_non_interactive(cli)?
    };

    if let SandboxSnsConfig::Real { endpoint_arns } = &sns {
        let target = RealSnsConfirmationTarget {
            recipient: Some(recipient.clone()),
            endpoint_arns: endpoint_arns.clone(),
        };
        confirm_real_sns(cli.yes, interactive, input, diagnostics, &target)?;
    }

    Ok(SandboxConfig {
        database,
        redis,
        recipient,
        from_email: cli.from_email.clone(),
        digest_window: minutes_to_duration(digest_minutes),
        online_threshold: minutes_to_duration(online_minutes),
        is_blocked,
        sns,
        num_endpoints,
        signing_secret,
    })
}

fn resolve_postgres_target(
    cli_url: Option<&str>,
    env_url: Option<&str>,
    interactive: bool,
) -> Result<ValidatedPostgresTarget, ConfigResolutionError> {
    // Validate CLI or env URL immediately without echoing secrets as prompt defaults.
    if let Some(raw) = cli_url.or(env_url) {
        return Ok(parse_local_postgres_url(raw)?);
    }

    let raw = if interactive {
        map_inquire(
            inquire::Text::new("Postgres URL?")
                .with_default(DEFAULT_DATABASE_URL)
                .prompt(),
        )?
    } else {
        DEFAULT_DATABASE_URL.to_owned()
    };

    Ok(parse_local_postgres_url(&raw)?)
}

fn resolve_redis_target(
    cli_uri: Option<&str>,
    env_uri: Option<&str>,
    interactive: bool,
) -> Result<ValidatedRedisTarget, ConfigResolutionError> {
    if let Some(raw) = cli_uri.or(env_uri) {
        return Ok(parse_local_redis_url(raw)?);
    }

    let raw = if interactive {
        map_inquire(
            inquire::Text::new("Redis URL?")
                .with_default(DEFAULT_REDIS_URI)
                .prompt(),
        )?
    } else {
        DEFAULT_REDIS_URI.to_owned()
    };

    Ok(parse_local_redis_url(&raw)?)
}

type ResolvedWizardFields = (
    u64,
    u64,
    bool,
    NonZeroUsize,
    MacroUserIdStr<'static>,
    SandboxSnsConfig,
);

fn resolve_non_interactive(cli: &Cli) -> Result<ResolvedWizardFields, ConfigResolutionError> {
    let mut missing = Vec::new();
    if cli.sns_mode.is_none() {
        missing.push("--sns-mode");
    }
    if cli.recipient_email.is_none() {
        missing.push("--recipient-email");
    }
    if !missing.is_empty() {
        return Err(ConfigResolutionError::Operational(report!(
            "interactive terminal required for configuration wizard; pass {} or run in a TTY",
            missing.join(", ")
        )));
    }

    let sns_kind = match cli.sns_mode {
        Some(arg) => SnsModeKind::from(arg),
        None => {
            return Err(ConfigResolutionError::Operational(report!(
                "missing required flag --sns-mode"
            )));
        }
    };
    let recipient = match &cli.recipient_email {
        Some(recipient) => recipient.clone(),
        None => {
            return Err(ConfigResolutionError::Operational(report!(
                "missing required flag --recipient-email"
            )));
        }
    };

    let digest_minutes = cli
        .digest_window_minutes
        .unwrap_or(DEFAULT_DIGEST_WINDOW_MINUTES);
    let online_minutes = cli
        .online_threshold_minutes
        .unwrap_or(DEFAULT_ONLINE_THRESHOLD_MINUTES);
    let is_blocked = cli.blocked.unwrap_or(false);

    let (num_endpoints, sns) = match sns_kind {
        SnsModeKind::Mock => {
            let num = cli.num_endpoints.unwrap_or_else(default_num_endpoints);
            (num, SandboxSnsConfig::Mock)
        }
        SnsModeKind::Real => {
            if cli.endpoint_arn.is_empty() {
                return Err(ConfigResolutionError::Operational(report!(
                    "--endpoint-arn is required when --sns-mode real is used non-interactively"
                )));
            }
            let num = match cli.num_endpoints {
                Some(explicit) => {
                    if cli.endpoint_arn.len() != explicit.get() {
                        return Err(ConfigResolutionError::Operational(report!(
                            "expected {} --endpoint-arn value(s) for --num-endpoints {}, got {}",
                            explicit.get(),
                            explicit.get(),
                            cli.endpoint_arn.len()
                        )));
                    }
                    explicit
                }
                None => NonZeroUsize::new(cli.endpoint_arn.len()).ok_or_else(|| {
                    ConfigResolutionError::Operational(report!(
                        "--endpoint-arn is required for real SNS mode"
                    ))
                })?,
            };
            (
                num,
                SandboxSnsConfig::Real {
                    endpoint_arns: cli.endpoint_arn.clone(),
                },
            )
        }
    };

    Ok((
        digest_minutes,
        online_minutes,
        is_blocked,
        num_endpoints,
        recipient,
        sns,
    ))
}

fn resolve_interactive(cli: &Cli) -> Result<ResolvedWizardFields, ConfigResolutionError> {
    let digest_minutes = match cli.digest_window_minutes {
        Some(minutes) => minutes,
        None => map_inquire(
            inquire::CustomType::<u64>::new("Digest window (minutes)?")
                .with_default(DEFAULT_DIGEST_WINDOW_MINUTES)
                .prompt(),
        )?,
    };

    let online_minutes = match cli.online_threshold_minutes {
        Some(minutes) => minutes,
        None => map_inquire(
            inquire::CustomType::<u64>::new("Online duration threshold (minutes)?")
                .with_default(DEFAULT_ONLINE_THRESHOLD_MINUTES)
                .prompt(),
        )?,
    };

    let is_blocked = match cli.blocked {
        Some(blocked) => blocked,
        None => map_inquire(
            inquire::Confirm::new("Is this notification type blocked from email?")
                .with_default(false)
                .prompt(),
        )?,
    };

    let sns_kind = match cli.sns_mode {
        Some(arg) => SnsModeKind::from(arg),
        None => {
            let choice = map_inquire(
                inquire::Select::new(
                    "SNS mode?",
                    vec![WizardSnsChoice::Mock, WizardSnsChoice::Real],
                )
                .prompt(),
            )?;
            match choice {
                WizardSnsChoice::Mock => SnsModeKind::Mock,
                WizardSnsChoice::Real => SnsModeKind::Real,
            }
        }
    };

    let initial_arns = match sns_kind {
        SnsModeKind::Mock => {
            if !cli.endpoint_arn.is_empty() {
                return Err(ConfigResolutionError::Refused(
                    TargetRefusal::EndpointArnWithMockSns,
                ));
            }
            Vec::new()
        }
        SnsModeKind::Real => {
            if cli.endpoint_arn.is_empty() {
                let raw = map_inquire(inquire::Text::new("SNS endpoint ARN?").prompt())?;
                vec![SnsEndpointArn::parse(&raw)?]
            } else {
                cli.endpoint_arn.clone()
            }
        }
    };

    let default_count = if initial_arns.is_empty() {
        default_num_endpoints()
    } else {
        NonZeroUsize::new(initial_arns.len()).unwrap_or_else(default_num_endpoints)
    };

    let num_endpoints = match cli.num_endpoints {
        Some(count) => count,
        None => map_inquire(
            inquire::CustomType::<NonZeroUsize>::new("Number of iOS endpoints for user?")
                .with_default(default_count)
                .prompt(),
        )?,
    };

    let sns = match sns_kind {
        SnsModeKind::Mock => SandboxSnsConfig::Mock,
        SnsModeKind::Real => {
            let endpoint_arns = resolve_interactive_endpoint_arns(initial_arns, num_endpoints)?;
            SandboxSnsConfig::Real { endpoint_arns }
        }
    };

    let recipient = match &cli.recipient_email {
        Some(recipient) => recipient.clone(),
        None => {
            let raw = map_inquire(
                inquire::Text::new("Recipient email?")
                    .with_default(DEFAULT_RECIPIENT_EMAIL)
                    .prompt(),
            )?;
            parse_recipient_email(&raw)
                .map_err(|msg| ConfigResolutionError::Operational(report!("{msg}")))?
        }
    };

    Ok((
        digest_minutes,
        online_minutes,
        is_blocked,
        num_endpoints,
        recipient,
        sns,
    ))
}

fn resolve_interactive_endpoint_arns(
    initial_arns: Vec<SnsEndpointArn>,
    num_endpoints: NonZeroUsize,
) -> Result<Vec<SnsEndpointArn>, ConfigResolutionError> {
    if initial_arns.len() == num_endpoints.get() {
        return Ok(initial_arns);
    }

    if initial_arns.len() > num_endpoints.get() {
        return Err(ConfigResolutionError::Operational(report!(
            "provided {} --endpoint-arn values, which exceeds --num-endpoints {}",
            initial_arns.len(),
            num_endpoints.get()
        )));
    }

    let default_arn = initial_arns.first().ok_or_else(|| {
        ConfigResolutionError::Operational(report!("missing initial SNS endpoint ARN"))
    })?;

    let mut resolved = Vec::with_capacity(num_endpoints.get());
    for i in 1..=num_endpoints.get() {
        if let Some(existing) = initial_arns.get(i - 1)
            && initial_arns.len() > 1
        {
            resolved.push(existing.clone());
            continue;
        }
        let raw = map_inquire(
            inquire::Text::new(&format!("Endpoint ARN for endpoint-{i}?"))
                .with_default(default_arn.as_str())
                .prompt(),
        )?;
        resolved.push(SnsEndpointArn::parse(&raw)?);
    }

    Ok(resolved)
}

fn default_num_endpoints() -> NonZeroUsize {
    NonZeroUsize::MIN.saturating_add(DEFAULT_NUM_ENDPOINTS - 1)
}

fn map_inquire<T>(result: Result<T, InquireError>) -> Result<T, ConfigResolutionError> {
    match result {
        Ok(value) => Ok(value),
        Err(InquireError::OperationInterrupted | InquireError::OperationCanceled) => {
            Err(ConfigResolutionError::Cancelled)
        }
        Err(err) => Err(ConfigResolutionError::Operational(report!(
            "interactive prompt failed: {err}"
        ))),
    }
}
