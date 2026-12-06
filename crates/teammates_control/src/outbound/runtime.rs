//! The `runtime` area over `hosted_runtimes`' [`RuntimeAdmin`].

use hosted_runtimes::domain::ports::{ReleaseChannels, RuntimeReleaseCatalog};
use hosted_runtimes::domain::release_channel::{PromoteRefusal, ReleaseChannelError};
use hosted_runtimes::domain::runtime_admin::{
    RuntimeAdmin, RuntimeAdminError, RuntimeCommand, RuntimeOutcome,
};
use hosted_runtimes::domain::runtime_update::RuntimeUpdateAdmin;
use hosted_runtimes::domain::service::Clock;

use crate::domain::{AdminError, RuntimeArea};

impl<Channels, Catalog, Time, Updates> RuntimeArea
    for RuntimeAdmin<Channels, Catalog, Time, Updates>
where
    Channels: ReleaseChannels + 'static,
    Catalog: RuntimeReleaseCatalog + 'static,
    Time: Clock + 'static,
    Updates: RuntimeUpdateAdmin + 'static,
{
    async fn run(&self, command: RuntimeCommand) -> Result<RuntimeOutcome, AdminError> {
        RuntimeAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error<Err: std::error::Error + Send + Sync + 'static>(
    error: RuntimeAdminError<Err>,
) -> AdminError {
    let message = error.to_string();
    match error {
        RuntimeAdminError::Unconfirmed(_) | RuntimeAdminError::Malformed => {
            AdminError::Invalid { message }
        }
        RuntimeAdminError::Changed { .. }
        | RuntimeAdminError::AlreadyEnded { .. }
        | RuntimeAdminError::NotHeld { .. } => AdminError::Conflict { message },
        RuntimeAdminError::UnknownUpdate(_) => AdminError::NotFound { message },
        RuntimeAdminError::Started(_) => AdminError::Refused { message },
        RuntimeAdminError::NoRelease
        | RuntimeAdminError::Refused(
            PromoteRefusal::NotReleased(_) | PromoteRefusal::WrongMajor { .. },
        ) => AdminError::Refused { message },
        RuntimeAdminError::Refused(PromoteRefusal::Catalog(error))
        | RuntimeAdminError::Catalog(error) => {
            tracing::error!(error = ?error, "release catalog could not be read");
            AdminError::Upstream {
                message: "the release catalog could not be read".to_owned(),
            }
        }
        RuntimeAdminError::NoFleet => AdminError::Unavailable { message },
        RuntimeAdminError::Channel(error) => match error {
            ReleaseChannelError::NotFound(_) | ReleaseChannelError::UnknownComputer(_) => {
                AdminError::NotFound { message }
            }
            ReleaseChannelError::Exists(_)
            | ReleaseChannelError::DefaultTaken
            | ReleaseChannelError::Changed(_) => AdminError::Conflict { message },
            ReleaseChannelError::WrongMajor { .. } | ReleaseChannelError::BuildMetadata(_) => {
                AdminError::Refused { message }
            }
            ReleaseChannelError::Storage(error) => {
                tracing::error!(error = ?error, "release channel storage failed");
                AdminError::Internal
            }
        },
        RuntimeAdminError::Computer(error) => {
            tracing::error!(error = ?error, "runtime update request failed");
            AdminError::Internal
        }
    }
}
