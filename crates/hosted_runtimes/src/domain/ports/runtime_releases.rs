//! Port for the teammate runtime release catalog.

use std::future::Future;

use semver::Version;

use crate::domain::runtime_release::{RuntimeCatalogError, RuntimeRelease};

/// Short-lived download URLs of release bundles, for a guest to fetch.
pub trait BundleUrls: Send + Sync {
    /// A URL that downloads `release`'s bundle archive for `lifetime`. It
    /// grants access: never log or store it beyond the update it is for.
    fn bundle_url(
        &self,
        release: &RuntimeRelease,
        lifetime: std::time::Duration,
    ) -> impl Future<Output = Result<String, RuntimeCatalogError>> + Send;
}

/// The published teammate runtime releases. Read-only: only CI writes the
/// catalog.
pub trait RuntimeReleaseCatalog: Send + Sync {
    /// Every released version, oldest first by SemVer precedence. Objects
    /// that name no version are skipped with a warning.
    fn list_versions(
        &self,
    ) -> impl Future<Output = Result<Vec<Version>, RuntimeCatalogError>> + Send;

    /// `version`'s release, or `None` when it has none.
    fn get(
        &self,
        version: &Version,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, RuntimeCatalogError>> + Send;

    /// The release of `major` with the highest SemVer precedence,
    /// prereleases excluded: a channel follows the newest release its agents'
    /// template can take (a new major changes the template contract), and a
    /// prerelease reaches a channel only by promotion. A malformed or
    /// vanished record is skipped with a warning for the next highest; only
    /// an unreadable catalog fails.
    fn newest_in_major(
        &self,
        major: u64,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, RuntimeCatalogError>> + Send {
        async move {
            let versions = self.list_versions().await?;
            for version in versions
                .iter()
                .rev()
                .filter(|version| version.major == major && version.pre.is_empty())
            {
                match self.get(version).await {
                    Ok(Some(release)) => return Ok(Some(release)),
                    Ok(None) => {
                        tracing::warn!(%version, "a listed runtime release has no record");
                    }
                    Err(RuntimeCatalogError::Malformed { version, source }) => {
                        tracing::warn!(%version, error = %source, "skipping a malformed runtime release");
                    }
                    Err(error) => return Err(error),
                }
            }
            Ok(None)
        }
    }
}
