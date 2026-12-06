//! The `computers` area over `hosted_runtimes`' [`ComputerAdmin`].

use hosted_runtimes::domain::computer_admin::{
    ComputerAdmin, ComputerAdminError, ComputerCommand, ComputerOperations, ComputerOutcome,
};
use hosted_runtimes::domain::service::ComputerError;

use crate::domain::{AdminError, ComputersArea};

impl<Operations: ComputerOperations> ComputersArea for ComputerAdmin<Operations> {
    async fn run(&self, command: ComputerCommand) -> Result<ComputerOutcome, AdminError> {
        ComputerAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error(error: ComputerAdminError) -> AdminError {
    let message = error.to_string();
    match error {
        ComputerAdminError::Unconfirmed | ComputerAdminError::UserId => {
            AdminError::Invalid { message }
        }
        ComputerAdminError::NoFleet => AdminError::Unavailable { message },
        ComputerAdminError::NotFound => AdminError::NotFound { message },
        ComputerAdminError::NotRedeliverable(_) => AdminError::Conflict { message },
        ComputerAdminError::Computer(error) => match error {
            ComputerError::BadRequest(_)
            | ComputerError::NeedsAttention
            | ComputerError::Rejected(_) => AdminError::Conflict { message },
            error if error.is_storage_unavailable() => AdminError::Unavailable {
                message: "storage is unavailable: retry".to_owned(),
            },
            error => {
                tracing::error!(error = ?error, "computer command failed");
                AdminError::Internal
            }
        },
    }
}
