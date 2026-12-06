//! The `images` area over `hosted_runtimes`' [`ImageAdmin`].

use hosted_runtimes::domain::image_admin::{
    ImageAdmin, ImageAdminError, ImageCatalog, ImagesCommand, ImagesOutcome,
};
use hosted_runtimes::domain::service::Clock;

use crate::domain::{AdminError, ImagesArea};

impl<Catalog, Time> ImagesArea for ImageAdmin<Catalog, Time>
where
    Catalog: ImageCatalog,
    Time: Clock + 'static,
{
    async fn run(&self, command: ImagesCommand) -> Result<ImagesOutcome, AdminError> {
        ImageAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error<Err: std::error::Error + Send + Sync + 'static>(
    error: ImageAdminError<Err>,
) -> AdminError {
    let message = error.to_string();
    match error {
        ImageAdminError::Files(_) => AdminError::Invalid { message },
        ImageAdminError::NotPublished(_) => AdminError::NotFound { message },
        ImageAdminError::Changed { .. } => AdminError::Conflict { message },
        ImageAdminError::VersionReused(_) | ImageAdminError::NotStaged(_) => {
            AdminError::Refused { message }
        }
        ImageAdminError::Storage(error) => {
            tracing::error!(error = ?error, "image storage failed");
            AdminError::Internal
        }
    }
}
