//! The desired runtime and one computer's update, over in-memory channels,
//! catalog and computer operator.

use semver::Version;

use super::*;
use crate::domain::fakes::{FakeReleaseCatalog, FakeReleaseChannels, FixedClock};
use crate::domain::runtime_release::release_key;
use crate::domain::runtime_update::RuntimeUpdateResult;

/// No computer operator: every request is refused before it is reached.
struct NoUpdates;

impl RuntimeUpdateAdmin for NoUpdates {
    async fn request(
        &self,
        _computer: ComputerId,
        _bundle: &RuntimeBundle,
    ) -> Result<RuntimeUpdateRequested, ComputerError> {
        Ok(RuntimeUpdateRequested::Ineligible)
    }

    async fn outcome(&self, _id: Uuid) -> Result<Option<RuntimeUpdateResult>, ComputerError> {
        Ok(None)
    }

    async fn abandon(&self, _id: Uuid) -> Result<RuntimeUpdateAbandoned, ComputerError> {
        Ok(RuntimeUpdateAbandoned::NotFound)
    }

    async fn clear_hold(&self, _id: Uuid) -> Result<RuntimeUpdateHoldCleared, ComputerError> {
        Ok(RuntimeUpdateHoldCleared::NotFound)
    }
}

/// Answers every abandon and every clear with what storage found.
struct Abandons(RuntimeUpdateAbandoned, RuntimeUpdateHoldCleared);

impl RuntimeUpdateAdmin for Abandons {
    async fn request(
        &self,
        _computer: ComputerId,
        _bundle: &RuntimeBundle,
    ) -> Result<RuntimeUpdateRequested, ComputerError> {
        Ok(RuntimeUpdateRequested::Ineligible)
    }

    async fn outcome(&self, _id: Uuid) -> Result<Option<RuntimeUpdateResult>, ComputerError> {
        Ok(None)
    }

    async fn abandon(&self, _id: Uuid) -> Result<RuntimeUpdateAbandoned, ComputerError> {
        Ok(self.0)
    }

    async fn clear_hold(&self, _id: Uuid) -> Result<RuntimeUpdateHoldCleared, ComputerError> {
        Ok(self.1)
    }
}

type Admin = RuntimeAdmin<FakeReleaseChannels, FakeReleaseCatalog, FixedClock, NoUpdates>;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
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

/// 1.1.0, 1.2.0 and 2.0.0 released; no channel yet.
fn admin(channels: FakeReleaseChannels) -> Admin {
    let catalog = FakeReleaseCatalog::default();
    for released in ["1.1.0", "1.2.0", "2.0.0"] {
        publish(&catalog, released);
    }
    RuntimeAdmin::new(channels, catalog, FixedClock, None)
}

fn set(choice: RuntimeChoice, expected: Option<&str>) -> RuntimeCommand {
    RuntimeCommand::SetDesired {
        choice,
        expected: expected.map(version),
    }
}

fn pinned(text: &str) -> RuntimeChoice {
    RuntimeChoice::Version {
        version: version(text),
    }
}

#[tokio::test]
async fn the_first_desired_version_makes_a_default_channel_that_rolls_everything_at_once() {
    let admin = admin(FakeReleaseChannels::default());

    let outcome = admin.run(set(pinned("1.1.0"), None)).await.unwrap();

    let RuntimeOutcome::Desired {
        desired: Some(desired),
    } = outcome
    else {
        panic!("not the desired runtime: {outcome:?}");
    };
    assert_eq!(desired.version, Some(version("1.1.0")));
    assert!(!desired.follow_newest);
    assert_eq!(desired.rolling, None);
    let channel = admin.channels.default_channel().await.unwrap().unwrap();
    assert_eq!(channel.name.as_str(), DEFAULT_CHANNEL);
    assert_eq!(channel.settings.batches.percents(), &[100]);
    assert!(!channel.settings.pause_on_rollback);
    assert!(channel.settings.is_default);
}

#[tokio::test]
async fn setting_it_from_a_stale_read_is_refused_with_what_it_is_now() {
    let admin = admin(FakeReleaseChannels::default());
    admin.run(set(pinned("1.1.0"), None)).await.unwrap();

    let refused = admin.run(set(pinned("1.2.0"), Some("1.0.0"))).await;

    assert!(matches!(
        refused,
        Err(RuntimeAdminError::Changed { current: Some(current) }) if current == version("1.1.0")
    ));
    let RuntimeOutcome::Desired { desired } = admin.run(RuntimeCommand::Desired {}).await.unwrap()
    else {
        panic!("not the desired runtime");
    };
    assert_eq!(desired.unwrap().version, Some(version("1.1.0")));
}

#[tokio::test]
async fn newest_takes_the_newest_release_of_any_major_and_follows_it() {
    let admin = admin(FakeReleaseChannels::default());
    admin.run(set(pinned("1.1.0"), None)).await.unwrap();

    let outcome = admin
        .run(set(RuntimeChoice::Newest, Some("1.1.0")))
        .await
        .unwrap();

    let RuntimeOutcome::Desired {
        desired: Some(desired),
    } = outcome
    else {
        panic!("not the desired runtime: {outcome:?}");
    };
    assert_eq!(desired.version, Some(version("2.0.0")));
    assert_eq!(desired.major, RuntimeMajor::try_new(2).unwrap());
    assert!(desired.follow_newest);
}

#[tokio::test]
async fn newest_needs_no_version_first() {
    let admin = admin(FakeReleaseChannels::default());

    admin.run(set(RuntimeChoice::Newest, None)).await.unwrap();

    let channel = admin.channels.default_channel().await.unwrap().unwrap();
    assert_eq!(channel.target, Some(version("2.0.0")));
    assert!(channel.settings.follow_newest);
}

#[tokio::test]
async fn a_version_of_another_major_moves_the_major_and_an_unreleased_one_is_refused() {
    let admin = admin(FakeReleaseChannels::default());
    admin.run(set(pinned("1.1.0"), None)).await.unwrap();

    admin
        .run(set(pinned("2.0.0"), Some("1.1.0")))
        .await
        .unwrap();
    let channel = admin.channels.default_channel().await.unwrap().unwrap();
    assert_eq!(channel.target, Some(version("2.0.0")));
    assert_eq!(channel.major, RuntimeMajor::try_new(2).unwrap());

    // And back: a rollback across majors is the same command.
    admin
        .run(set(pinned("1.2.0"), Some("2.0.0")))
        .await
        .unwrap();
    assert!(matches!(
        admin.run(set(pinned("1.3.0"), Some("1.2.0"))).await,
        Err(RuntimeAdminError::Refused(PromoteRefusal::NotReleased(_)))
    ));
}

#[tokio::test]
async fn a_default_channel_rolling_in_batches_is_made_all_at_once() {
    let channels = FakeReleaseChannels::default();
    channels
        .create(
            NewReleaseChannel {
                name: ChannelName::try_new("stable").unwrap(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    batches: BatchPlan::try_new(vec![10, 50, 100]).unwrap(),
                    pause_on_rollback: true,
                    is_default: true,
                    ..ChannelSettings::default()
                },
            },
            FixedClock.now(),
        )
        .await
        .unwrap();
    let admin = admin(channels);

    admin.run(set(pinned("1.2.0"), None)).await.unwrap();

    let channel = admin.channels.default_channel().await.unwrap().unwrap();
    assert_eq!(channel.name.as_str(), "stable");
    assert_eq!(channel.target, Some(version("1.2.0")));
    assert_eq!(channel.settings.batches.percents(), &[100]);
    assert!(!channel.settings.pause_on_rollback);
}

#[tokio::test]
async fn one_computers_update_needs_its_id_typed_and_a_fleet() {
    let admin = admin(FakeReleaseChannels::default());
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let bundle = RuntimeBundle {
        version: "a".repeat(40),
        digest: "b".repeat(64),
        url: "https://bucket.example.com/bundle".to_owned(),
    };

    assert!(matches!(
        admin
            .run(RuntimeCommand::Update {
                computer,
                bundle: bundle.clone(),
                confirm: ComputerId::new_from_uuid(Uuid::from_u128(2)),
            })
            .await,
        Err(RuntimeAdminError::Unconfirmed(_))
    ));
    assert!(matches!(
        admin
            .run(RuntimeCommand::Status {
                id: Uuid::from_u128(3)
            })
            .await,
        Err(RuntimeAdminError::NoFleet)
    ));
}

#[test]
fn a_runtime_update_command_never_prints_its_url() {
    let command = RuntimeCommand::Update {
        computer: ComputerId::new_from_uuid(Uuid::from_u128(1)),
        bundle: RuntimeBundle {
            version: "a".repeat(40),
            digest: "b".repeat(64),
            url: "https://bucket.example.com/bundle?X-Amz-Signature=secret".to_owned(),
        },
        confirm: ComputerId::new_from_uuid(Uuid::from_u128(1)),
    };
    assert!(!format!("{command:?}").contains("X-Amz-Signature"));
}

#[tokio::test]
async fn the_desired_release_is_the_desired_version_with_its_record() {
    let admin = admin(FakeReleaseChannels::default());
    assert!(
        desired_release(&admin.channels, &admin.catalog)
            .await
            .unwrap()
            .is_none()
    );

    admin.run(set(pinned("1.2.0"), None)).await.unwrap();

    let release = desired_release(&admin.channels, &admin.catalog)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(release.version(), &version("1.2.0"));
}

#[tokio::test]
async fn an_abandon_needs_the_update_typed_and_is_refused_once_its_guest_started_it() {
    let id = Uuid::from_u128(7);
    let abandon = |confirm| RuntimeCommand::Abandon {
        id,
        reason: AbandonReason::Recreate,
        confirm,
    };
    let answering = |found| {
        RuntimeAdmin::new(
            FakeReleaseChannels::default(),
            FakeReleaseCatalog::default(),
            FixedClock,
            Some(Arc::new(Abandons(
                found,
                RuntimeUpdateHoldCleared::NotFound,
            ))),
        )
    };

    let abandoned = answering(RuntimeUpdateAbandoned::Abandoned);
    assert!(matches!(
        abandoned.run(abandon(Uuid::from_u128(8))).await,
        Err(RuntimeAdminError::Unconfirmed(_))
    ));
    assert_eq!(
        abandoned.run(abandon(id)).await.unwrap(),
        RuntimeOutcome::Abandoned { id }
    );
    assert!(matches!(
        answering(RuntimeUpdateAbandoned::Started)
            .run(abandon(id))
            .await,
        Err(RuntimeAdminError::Started(_))
    ));
    assert!(matches!(
        answering(RuntimeUpdateAbandoned::Settled(
            RuntimeUpdateOutcome::Applied
        ))
        .run(abandon(id))
        .await,
        Err(RuntimeAdminError::AlreadyEnded {
            outcome: RuntimeUpdateOutcome::Applied,
            ..
        })
    ));
    assert!(matches!(
        answering(RuntimeUpdateAbandoned::NotFound)
            .run(abandon(id))
            .await,
        Err(RuntimeAdminError::UnknownUpdate(_))
    ));
    // Where this service runs no computers, there is nothing to abandon.
    assert!(matches!(
        admin(FakeReleaseChannels::default()).run(abandon(id)).await,
        Err(RuntimeAdminError::NoFleet)
    ));
}

#[tokio::test]
async fn clearing_a_hold_needs_the_update_typed_and_only_a_needs_operator_one_clears() {
    let id = Uuid::from_u128(7);
    let clear = |confirm| RuntimeCommand::ClearHold { id, confirm };
    let answering = |found| {
        RuntimeAdmin::new(
            FakeReleaseChannels::default(),
            FakeReleaseCatalog::default(),
            FixedClock,
            Some(Arc::new(Abandons(RuntimeUpdateAbandoned::NotFound, found))),
        )
    };

    let cleared = answering(RuntimeUpdateHoldCleared::Cleared);
    assert!(matches!(
        cleared.run(clear(Uuid::from_u128(8))).await,
        Err(RuntimeAdminError::Unconfirmed(_))
    ));
    assert_eq!(
        cleared.run(clear(id)).await.unwrap(),
        RuntimeOutcome::HoldCleared { id }
    );
    assert!(matches!(
        answering(RuntimeUpdateHoldCleared::NotHeld(Some(
            RuntimeUpdateOutcome::Applied
        )))
        .run(clear(id))
        .await,
        Err(RuntimeAdminError::NotHeld {
            outcome: Some(RuntimeUpdateOutcome::Applied),
            ..
        })
    ));
    assert!(matches!(
        answering(RuntimeUpdateHoldCleared::NotHeld(None))
            .run(clear(id))
            .await,
        Err(RuntimeAdminError::NotHeld { outcome: None, .. })
    ));
    assert!(matches!(
        answering(RuntimeUpdateHoldCleared::NotFound)
            .run(clear(id))
            .await,
        Err(RuntimeAdminError::UnknownUpdate(_))
    ));
    assert!(matches!(
        admin(FakeReleaseChannels::default()).run(clear(id)).await,
        Err(RuntimeAdminError::NoFleet)
    ));
}

#[test]
fn an_abandon_names_its_update_and_reason_for_the_audit_log() {
    let id = Uuid::from_u128(7);
    let command = RuntimeCommand::Abandon {
        id,
        reason: AbandonReason::Recreate,
        confirm: id,
    };
    assert_eq!(command.target(), Some(id.to_string()));
    assert_eq!(command.reason(), Some("recreate"));
    assert_eq!(RuntimeCommand::Desired {}.reason(), None);
}
