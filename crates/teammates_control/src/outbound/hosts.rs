//! The `hosts` area over `hosted_runtimes`' [`HostAdmin`].

use hosted_runtimes::domain::host_admin::{HostAdmin, HostAdminError, HostCommand, HostOutcome};
use hosted_runtimes::domain::ports::HostAdminRepo;

use crate::domain::{AdminError, HostsArea};

impl<Repo: HostAdminRepo + 'static> HostsArea for HostAdmin<Repo> {
    async fn run(&self, command: HostCommand) -> Result<HostOutcome, AdminError> {
        HostAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error<Err: std::error::Error + Send + Sync + 'static>(
    error: HostAdminError<Err>,
) -> AdminError {
    let message = error.to_string();
    match error {
        HostAdminError::Name(_)
        | HostAdminError::Endpoint
        | HostAdminError::Certificate
        | HostAdminError::Unconfirmed(_) => AdminError::Invalid { message },
        HostAdminError::Settings(_) => AdminError::Refused { message },
        HostAdminError::Exists(_) => AdminError::Conflict { message },
        HostAdminError::Changed { current, .. } => AdminError::Conflict {
            message: format!("{message}; now {current:?}"),
        },
        HostAdminError::NotFound(_) => AdminError::NotFound { message },
        HostAdminError::Storage(error) => {
            tracing::error!(error = ?error, "host storage failed");
            AdminError::Internal
        }
    }
}
