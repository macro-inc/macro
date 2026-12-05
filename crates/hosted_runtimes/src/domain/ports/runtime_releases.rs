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
    /// prereleases excluded. A malformed or vanished record is skipped with
    /// a warning for the next highest; only an unreadable catalog fails.
    fn newest_in_major(
        &self,
        major: u64,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, RuntimeCatalogError>> + Send {
        newest_where(self, move |version| version.major == major)
    }

    /// The release of any major with the highest SemVer precedence,
    /// prereleases excluded: what an environment that follows the newest
    /// release runs. A brain that can't run it is refused by the guest
    /// updater (exit 6), not here.
    fn newest(
        &self,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, RuntimeCatalogError>> + Send {
        newest_where(self, |_| true)
    }
}

/// The highest non-prerelease `version` that `wanted` accepts and that has a
/// readable record.
async fn newest_where<Catalog: RuntimeReleaseCatalog + ?Sized>(
    catalog: &Catalog,
    wanted: impl Fn(&Version) -> bool + Send,
) -> Result<Option<RuntimeRelease>, RuntimeCatalogError> {
    let versions = catalog.list_versions().await?;
    for version in versions
        .iter()
        .rev()
        .filter(|version| wanted(version) && version.pre.is_empty())
    {
        match catalog.get(version).await {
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
