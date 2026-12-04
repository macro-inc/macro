//! Where reports are posted: the engineers' channel of the environment the
//! harness runs in. Channel ids are data of each environment, so they live
//! here, typed per environment, like `macro_service_urls`; an environment
//! without one files and traces reports but posts them nowhere.

use macro_env::Environment;
use uuid::Uuid;

/// The channel reports are posted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportTarget {
    /// The engineers' team channel.
    pub channel_id: Uuid,
}

/// Why the override could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReportTargetError {
    /// The override is set but unreadable.
    #[error(transparent)]
    Unreadable(#[from] macro_service_urls::ServiceUrlVarErr),
    /// The override is not a channel id.
    #[error("{OVERRIDE_ENV_VAR_NAME} is not a channel id")]
    NotAChannel,
}

/// Sets the channel in any environment (a local stack's own channel).
pub const OVERRIDE_ENV_VAR_NAME: &str = "OVERRIDE_TEAMMATE_REPORT_CHANNEL";

/// Production's #engineers, the Engineers team channel of Macro's own team.
pub const PROD_CHANNEL: Uuid = Uuid::from_u128(0x0195ce9f_747b_7179_98f4_a066bee619ee);

impl ReportTarget {
    /// The target of `environment`, or the override when it is set.
    pub fn for_environment(environment: Environment) -> Result<Option<Self>, ReportTargetError> {
        if let Some(value) = macro_service_urls::read_override_env(OVERRIDE_ENV_VAR_NAME)? {
            let channel_id =
                Uuid::parse_str(value.trim()).map_err(|_| ReportTargetError::NotAChannel)?;
            return Ok(Some(Self { channel_id }));
        }
        Ok(Self::default_for_environment(environment))
    }

    /// The target of `environment` without the override.
    pub const fn default_for_environment(environment: Environment) -> Option<Self> {
        match environment {
            Environment::Production => Some(Self {
                channel_id: PROD_CHANNEL,
            }),
            // Dev's channel is not chosen yet; dev reports are filed and
            // traced until it is.
            Environment::Develop | Environment::Local => None,
        }
    }
}
