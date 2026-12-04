//! The runtime a new agent computer installs before its agent first starts:
//! the release its environment's computers follow, so a new teammate's first
//! wake runs it and no update lands in the middle of that wake.

use crate::domain::ports::{BundleUrls, ReleaseChannels, RuntimeReleaseCatalog};
use crate::domain::release_rollout::BUNDLE_URL_LIFETIME;
use crate::domain::runtime_update::{FirstRuntime, FirstRuntimeBundle, RuntimeBundle};

#[cfg(test)]
mod test;

/// The default release channel's target, as a bundle from the release
/// catalog. A computer pinned to another channel installs the default's too:
/// its own channel's rollout moves it after its agent started, as before.
pub struct DesiredFirstRuntime<Channels, Catalog, Bundles> {
    channels: Channels,
    catalog: Catalog,
    bundles: Bundles,
}

impl<Channels, Catalog, Bundles> DesiredFirstRuntime<Channels, Catalog, Bundles> {
    /// The lookup over these ports.
    pub fn new(channels: Channels, catalog: Catalog, bundles: Bundles) -> Self {
        Self {
            channels,
            catalog,
            bundles,
        }
    }
}

impl<Channels, Catalog, Bundles> FirstRuntime for DesiredFirstRuntime<Channels, Catalog, Bundles>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Bundles: BundleUrls,
{
    fn first_runtime(
        &self,
    ) -> futures::future::BoxFuture<'_, Result<Option<FirstRuntimeBundle>, rootcause::Report>> {
        Box::pin(async move {
            let Some(channel) = self
                .channels
                .default_channel()
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            else {
                return Ok(None);
            };
            let Some(version) = channel.target else {
                return Ok(None);
            };
            let Some(release) = self
                .catalog
                .get(&version)
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            else {
                return Ok(None);
            };
            let url = self
                .bundles
                .bundle_url(&release, BUNDLE_URL_LIFETIME)
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
            Ok(Some(FirstRuntimeBundle {
                release: version,
                bundle: RuntimeBundle {
                    version: release.source_sha().to_owned(),
                    digest: release.digest().to_owned(),
                    url,
                },
            }))
        })
    }
}
