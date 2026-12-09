//! Sandbox configuration models, device endpoint construction, and process outcomes.

use std::{collections::HashMap, num::NonZeroUsize, process::ExitCode, time::Duration};

use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use notification_core::models::DeviceEndpoint;

use crate::core::target::{
    SigningSecret, SnsEndpointArn, ValidatedEmail, ValidatedPostgresTarget, ValidatedRedisTarget,
};

pub(crate) const DEFAULT_RECIPIENT_EMAIL: &str = "sandbox-user@example.com";
pub(crate) const DEFAULT_FROM_EMAIL: &str = "notif-sandbox@example.com";
pub(crate) const DEFAULT_SENDER_EMAIL: &str = "fake-user@example.com";
pub(crate) const DEFAULT_DIGEST_WINDOW_MINUTES: u64 = 30;
pub(crate) const DEFAULT_ONLINE_THRESHOLD_MINUTES: u64 = 5;
pub(crate) const DEFAULT_NUM_ENDPOINTS: usize = 2;
pub(crate) const DEFAULT_APNS_BUNDLE_ID: &str = "com.macro.app.prod";

/// Exhaustive process outcome mapped to documented exit codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Completed normally (quit or cooperative Ctrl-C shutdown).
    Success,
    /// Operational or runtime failure.
    Failed,
    /// Policy, target safety, or confirmation refusal.
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}

/// Selected SNS delivery mode for the sandbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SnsModeKind {
    Mock,
    Real,
}

/// Resolved SNS configuration after endpoint ARNs are validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SandboxSnsConfig {
    Mock,
    Real { endpoint_arns: Vec<SnsEndpointArn> },
}

/// Details presented to the operator on stderr before enabling real AWS SNS publishing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RealSnsConfirmationTarget {
    pub(crate) recipient: Option<MacroUserIdStr<'static>>,
    pub(crate) endpoint_arns: Vec<SnsEndpointArn>,
}

/// Fully validated sandbox runtime configuration.
#[derive(Clone, Debug)]
pub(crate) struct SandboxConfig {
    pub(crate) database: ValidatedPostgresTarget,
    pub(crate) redis: ValidatedRedisTarget,
    pub(crate) recipient: MacroUserIdStr<'static>,
    pub(crate) from_email: ValidatedEmail,
    pub(crate) digest_window: Duration,
    pub(crate) online_threshold: Duration,
    pub(crate) is_blocked: bool,
    pub(crate) sns: SandboxSnsConfig,
    pub(crate) num_endpoints: NonZeroUsize,
    pub(crate) signing_secret: SigningSecret,
}

/// Convert minutes into a `Duration` without overflowing on extreme values.
pub(crate) fn minutes_to_duration(minutes: u64) -> Duration {
    Duration::from_secs(minutes.saturating_mul(60))
}

/// Build the sandbox iOS device endpoints map for a single recipient.
pub(crate) fn build_device_endpoints(
    user_id: &MacroUserIdStr<'static>,
    sns: &SandboxSnsConfig,
    num_endpoints: NonZeroUsize,
) -> HashMap<MacroUserIdStr<'static>, Vec<DeviceEndpoint>> {
    let endpoints: Vec<DeviceEndpoint> = match sns {
        SandboxSnsConfig::Mock => (1..=num_endpoints.get())
            .map(|i| {
                DeviceEndpoint::Ios(format!(
                    "arn:aws:sns:sandbox:000:endpoint/APNS/sandbox/endpoint-{i}"
                ))
            })
            .collect(),
        SandboxSnsConfig::Real { endpoint_arns } => endpoint_arns
            .iter()
            .map(|arn| DeviceEndpoint::Ios(arn.as_str().to_owned()))
            .collect(),
    };

    HashMap::from([(user_id.clone().into_owned(), endpoints)])
}
