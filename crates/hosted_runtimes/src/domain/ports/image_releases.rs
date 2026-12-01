//! Port for the guest image release catalog.

use std::future::Future;

use semver::Version;

use crate::domain::image_release::{ImageCatalogError, ImageRelease};
use crate::domain::image_upgrade::ImageSource;

/// The published guest image releases, and short-lived URLs of their files
/// for hosts to stage. Read-only: only CI writes the catalog.
pub trait ImageReleaseCatalog: Send + Sync {
    /// Every released version, oldest first by SemVer precedence. Objects
    /// that name no version are skipped with a warning.
    fn list_image_versions(
        &self,
    ) -> impl Future<Output = Result<Vec<Version>, ImageCatalogError>> + Send;

    /// `version`'s release, or `None` when it has none.
    fn get_image(
        &self,
        version: &Version,
    ) -> impl Future<Output = Result<Option<ImageRelease>, ImageCatalogError>> + Send;

    /// URLs that download each of `release`'s files for `lifetime`. They
    /// grant access: hand them only to the host that stages the image.
    fn image_sources(
        &self,
        release: &ImageRelease,
        lifetime: std::time::Duration,
    ) -> impl Future<Output = Result<Vec<ImageSource>, ImageCatalogError>> + Send;

    /// The newest release whose baked teammate runtime is of `runtime_major`,
    /// prereleases excluded: a channel's agents can take only their own
    /// runtime major. A malformed or vanished record is skipped with a
    /// warning for the next highest; only an unreadable catalog fails.
    fn newest_image_for_runtime_major(
        &self,
        runtime_major: u64,
    ) -> impl Future<Output = Result<Option<ImageRelease>, ImageCatalogError>> + Send {
        async move {
            let versions = self.list_image_versions().await?;
            for version in versions
                .iter()
                .rev()
                .filter(|version| version.pre.is_empty())
            {
                match self.get_image(version).await {
                    Ok(Some(release)) if release.runtime_version().major == runtime_major => {
                        return Ok(Some(release));
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        tracing::warn!(%version, "a listed image release has no record");
                    }
                    Err(ImageCatalogError::Malformed { version, source }) => {
                        tracing::warn!(%version, error = %source, "skipping a malformed image release");
                    }
                    Err(error) => return Err(error),
                }
            }
            Ok(None)
        }
    }
}
