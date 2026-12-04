use semver::Version;

use super::*;
use crate::domain::fakes::{FakeReleaseCatalog, FakeReleaseChannels, now};
use crate::domain::release_channel::{
    ChannelName, ChannelSettings, NewReleaseChannel, RuntimeMajor,
};
use crate::domain::runtime_release::{RuntimeCatalogError, RuntimeRelease, release_key};

const SHA: &str = "4444444444444444444444444444444444444444";
const DIGEST: &str = "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c";

struct FakeBundleUrls;

impl BundleUrls for FakeBundleUrls {
    async fn bundle_url(
        &self,
        release: &RuntimeRelease,
        _lifetime: std::time::Duration,
    ) -> Result<String, RuntimeCatalogError> {
        Ok(format!(
            "https://teammate-runtime.s3.us-east-1.amazonaws.com/{}?X-Amz-Signature=fake",
            release.bundle_key()
        ))
    }
}

fn catalog() -> FakeReleaseCatalog {
    let catalog = FakeReleaseCatalog::default();
    catalog.put(
        &release_key(&Version::new(4, 0, 5)),
        serde_json::json!({
            "version": "4.0.5",
            "sourceSha": SHA,
            "digest": DIGEST,
            "muppetApi": 11,
            "major": 4,
            "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime.drv",
        })
        .to_string(),
    );
    catalog
}

async fn default_channel(channels: &FakeReleaseChannels) -> ChannelName {
    let name = ChannelName::try_new("dev4").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: name.clone(),
                major: RuntimeMajor::try_new(4).unwrap(),
                settings: ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
            },
            now(),
        )
        .await
        .unwrap();
    name
}

#[tokio::test]
async fn a_new_computer_installs_the_default_channels_target_from_the_catalog() {
    let channels = FakeReleaseChannels::default();
    let name = default_channel(&channels).await;
    channels
        .set_target(&name, None, &Version::new(4, 0, 5), now())
        .await
        .unwrap();

    let first = DesiredFirstRuntime::new(channels, catalog(), FakeBundleUrls)
        .first_runtime()
        .await
        .unwrap()
        .unwrap();

    assert_eq!(first.release, Version::new(4, 0, 5));
    assert_eq!(first.bundle.version, SHA);
    assert_eq!(first.bundle.digest, DIGEST);
    assert!(first.bundle.url.contains(SHA));
}

#[tokio::test]
async fn with_no_default_channel_or_no_target_nothing_is_installed() {
    let none = DesiredFirstRuntime::new(FakeReleaseChannels::default(), catalog(), FakeBundleUrls);
    assert!(none.first_runtime().await.unwrap().is_none());

    let channels = FakeReleaseChannels::default();
    default_channel(&channels).await;
    let untargeted = DesiredFirstRuntime::new(channels, catalog(), FakeBundleUrls);
    assert!(untargeted.first_runtime().await.unwrap().is_none());
}
