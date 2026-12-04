//! An operator's channel commands over in-memory channels and catalog.

use semver::Version;

use super::*;
use crate::domain::fakes::{FakeReleaseCatalog, FakeReleaseChannels, FixedClock};
use crate::domain::release_channel::RuntimeMajor;
use crate::domain::runtime_release::release_key;

type Admin = ChannelAdmin<FakeReleaseChannels, FakeReleaseCatalog, FixedClock>;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn stable() -> ChannelName {
    ChannelName::try_new("stable").unwrap()
}

/// A release record as the release workflow writes it.
fn publish(catalog: &FakeReleaseCatalog, text: &str) {
    let release = version(text);
    catalog.put(
        &release_key(&release),
        serde_json::json!({
            "version": text,
            "sourceSha": "1111111111111111111111111111111111111111",
            "digest": "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c",
            "muppetApi": 5,
            "major": release.major,
            "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime.drv",
        })
        .to_string(),
    );
}

/// `stable`, major 1, with 1.1.0, 1.2.0 and 2.0.0 released.
async fn admin() -> Admin {
    let catalog = FakeReleaseCatalog::default();
    for released in ["1.1.0", "1.2.0", "2.0.0"] {
        publish(&catalog, released);
    }
    let admin = ChannelAdmin::new(FakeReleaseChannels::default(), catalog, FixedClock);
    admin
        .create(NewReleaseChannel {
            name: stable(),
            major: RuntimeMajor::try_new(1).unwrap(),
            settings: ChannelSettings::default(),
        })
        .await
        .unwrap();
    admin
}

#[tokio::test]
async fn only_a_released_version_of_the_channels_major_is_rolled() {
    let admin = admin().await;
    assert!(matches!(
        admin.set_candidate(&stable(), &version("1.3.0")).await,
        Err(ChannelAdminError::Refused(PromoteRefusal::NotReleased(_)))
    ));
    assert!(matches!(
        admin.set_candidate(&stable(), &version("2.0.0")).await,
        Err(ChannelAdminError::Refused(
            PromoteRefusal::WrongMajor { .. }
        ))
    ));
    assert!(matches!(
        admin.set_target(&stable(), &version("1.3.0")).await,
        Err(ChannelAdminError::Refused(PromoteRefusal::NotReleased(_)))
    ));
    assert_eq!(admin.get(&stable()).await.unwrap().candidate, None);

    let rolling = admin
        .set_candidate(&stable(), &version("1.2.0"))
        .await
        .unwrap();
    assert_eq!(rolling.candidate, Some(version("1.2.0")));
    assert_eq!(rolling.target, None);
}

#[tokio::test]
async fn a_direct_target_drops_the_candidate() {
    let admin = admin().await;
    admin
        .set_candidate(&stable(), &version("1.2.0"))
        .await
        .unwrap();

    let rolled_back = admin
        .set_target(&stable(), &version("1.1.0"))
        .await
        .unwrap();

    assert_eq!(rolled_back.target, Some(version("1.1.0")));
    assert_eq!(rolled_back.candidate, None);
}

#[tokio::test]
async fn promoting_moves_only_the_named_candidate_of_an_unpaused_channel() {
    let admin = admin().await;
    admin
        .set_candidate(&stable(), &version("1.2.0"))
        .await
        .unwrap();
    assert!(!admin.promote(&stable(), &version("1.1.0")).await.unwrap());

    let reason = PauseReason::try_new("checking").unwrap();
    assert!(admin.pause(&stable(), &reason).await.unwrap());
    assert!(!admin.promote(&stable(), &version("1.2.0")).await.unwrap());
    assert!(admin.resume(&stable()).await.unwrap());

    assert!(admin.promote(&stable(), &version("1.2.0")).await.unwrap());
    let promoted = admin.get(&stable()).await.unwrap();
    assert_eq!(promoted.target, Some(version("1.2.0")));
    assert_eq!(promoted.candidate, None);
}

#[tokio::test]
async fn an_edit_from_a_stale_read_is_refused() {
    let admin = admin().await;
    let shown = admin.get(&stable()).await.unwrap().settings;
    let mut one = shown.clone();
    one.pause_on_rollback = false;
    admin.edit(&stable(), &shown, &one).await.unwrap();

    // A second edit made from the same view would undo the first.
    let mut other = shown.clone();
    other.is_default = true;
    assert!(matches!(
        admin.edit(&stable(), &shown, &other).await,
        Err(ChannelAdminError::Channel(ReleaseChannelError::Changed(name))) if name == stable()
    ));
}

#[tokio::test]
async fn an_unknown_channel_is_not_found() {
    let admin = admin().await;
    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        admin.set_candidate(&missing, &version("1.2.0")).await,
        Err(ChannelAdminError::Channel(ReleaseChannelError::NotFound(name))) if name == missing
    ));
}
