//! Typed clap command-line interface and closed interactive action enum.

use std::{fmt, num::NonZeroUsize};

use clap::{Parser, ValueEnum};
use macro_user_id::user_id::MacroUserIdStr;

use crate::core::{
    config::{DEFAULT_FROM_EMAIL, SnsModeKind},
    target::{SnsEndpointArn, TargetRefusal, ValidatedEmail},
};

/// Local-only interactive sandbox for testing notification digest and push delivery flows.
#[derive(Debug, Parser)]
#[command(
    name = "notification_sandbox",
    about = "Local-only interactive sandbox for testing notification delivery and email digests"
)]
pub(crate) struct Cli {
    /// Local loopback PostgreSQL URL (postgres:// or postgresql://).
    /// Falls back to DATABASE_URL, then postgres://user:password@localhost:5432/macrodb.
    #[arg(long, value_name = "URL")]
    pub(crate) database_url: Option<String>,

    /// Local loopback Redis URI (redis:// or rediss://).
    /// Falls back to REDIS_URI, then redis://localhost:6379.
    #[arg(long, value_name = "URI")]
    pub(crate) redis_uri: Option<String>,

    /// Recipient email address (converted to a Macro user ID).
    #[arg(long, value_name = "EMAIL", value_parser = parse_recipient_email)]
    pub(crate) recipient_email: Option<MacroUserIdStr<'static>>,

    /// Sender email address configured on the SES email adapter.
    #[arg(
        long,
        value_name = "EMAIL",
        default_value = DEFAULT_FROM_EMAIL,
        value_parser = parse_email
    )]
    pub(crate) from_email: ValidatedEmail,

    /// Digest batching window in minutes (default: 30).
    #[arg(long, value_name = "MINUTES")]
    pub(crate) digest_window_minutes: Option<u64>,

    /// Online duration threshold in minutes (default: 5).
    #[arg(long, value_name = "MINUTES")]
    pub(crate) online_threshold_minutes: Option<u64>,

    /// Whether the sandbox notification type is blocked from email digests.
    #[arg(long, num_args = 0..=1, default_missing_value = "true", value_name = "BOOL")]
    pub(crate) blocked: Option<bool>,

    /// SNS mobile push delivery mode.
    #[arg(long, value_enum)]
    pub(crate) sns_mode: Option<SnsModeArg>,

    /// Target AWS SNS endpoint ARN(s) when --sns-mode real is selected (repeatable).
    #[arg(long = "endpoint-arn", value_name = "ARN", value_parser = parse_endpoint_arn)]
    pub(crate) endpoint_arn: Vec<SnsEndpointArn>,

    /// Number of iOS device endpoints configured for the recipient (default: 2).
    #[arg(long, value_name = "COUNT")]
    pub(crate) num_endpoints: Option<NonZeroUsize>,

    /// Skip the interactive stderr confirmation gate before enabling real AWS SNS publishing.
    #[arg(long)]
    pub(crate) yes: bool,
}

impl Cli {
    /// Validate cross-flag invariants that clap cannot express statically.
    pub(crate) fn validate_flags(&self) -> Result<(), TargetRefusal> {
        if self.sns_mode == Some(SnsModeArg::Mock) && !self.endpoint_arn.is_empty() {
            return Err(TargetRefusal::EndpointArnWithMockSns);
        }

        Ok(())
    }
}

/// Closed CLI choice for SNS push mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum SnsModeArg {
    Mock,
    Real,
}

impl From<SnsModeArg> for SnsModeKind {
    fn from(value: SnsModeArg) -> Self {
        match value {
            SnsModeArg::Mock => Self::Mock,
            SnsModeArg::Real => Self::Real,
        }
    }
}

/// Closed set of interactive session actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SandboxAction {
    CreateAndSend,
    RunStateMachineC,
    PollDigestStatus,
    Quit,
}

impl SandboxAction {
    pub(crate) const ALL: [Self; 4] = [
        Self::CreateAndSend,
        Self::RunStateMachineC,
        Self::PollDigestStatus,
        Self::Quit,
    ];
}

impl fmt::Display for SandboxAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateAndSend => f.write_str("Create and send a notification"),
            Self::RunStateMachineC => f.write_str("Run StateMachineC (SNS failure reconciliation)"),
            Self::PollDigestStatus => f.write_str("Poll digest status"),
            Self::Quit => f.write_str("Quit"),
        }
    }
}

pub(crate) fn parse_recipient_email(value: &str) -> Result<MacroUserIdStr<'static>, String> {
    let email = ValidatedEmail::parse(value).map_err(str::to_owned)?;
    MacroUserIdStr::try_from_email(email.as_str())
        .map_err(|_| "expected a valid recipient email address".to_owned())
}

fn parse_email(value: &str) -> Result<ValidatedEmail, String> {
    ValidatedEmail::parse(value).map_err(str::to_owned)
}

fn parse_endpoint_arn(value: &str) -> Result<SnsEndpointArn, String> {
    SnsEndpointArn::parse(value).map_err(|err| err.to_string())
}
