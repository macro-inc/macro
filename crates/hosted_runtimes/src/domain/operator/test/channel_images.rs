//! The channel image pass against the two-host operator: the Firecracker
//! row stages what channels want, and a candidate it holds is promoted.

use semver::Version;

use super::host_scope::{MICROVM, two_host_operator};
use super::*;
use crate::domain::fakes::HOST;
use crate::domain::fakes::{FakeReleaseCatalog, FakeReleaseChannels};
use crate::domain::image_release::image_release_key;
use crate::domain::image_upgrade::{ImageFile, ImageFileName, Sha256, StagedImage};
use crate::domain::models::{HostConnection, HostName, HostRecord};
use crate::domain::ports::ReleaseChannels;
use crate::domain::release_channel::{
    ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, RuntimeMajor,
};

const SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";

fn files() -> Vec<ImageFile> {
    [
        ImageFileName::Vmlinux,
        ImageFileName::RootfsExt4,
        ImageFileName::BootArgs,
    ]
    .into_iter()
    .map(|name| ImageFile {
        name,
        sha256: Sha256::try_new(&"c".repeat(64)).unwrap(),
        bytes: 9,
    })
    .collect()
}

/// Release `version` with a baked teammate runtime of `runtime`.
fn release(catalog: &FakeReleaseCatalog, version: &str, runtime: &str) {
    let record = serde_json::json!({
        "version": version,
        "sourceSha": SHA,
        "drvPath": "/nix/store/aaaaaaaa-macro-box-firecracker.drv",
        "runtimeVersion": runtime,
        "files": files(),
    });
    catalog.put(
        &image_release_key(&Version::parse(version).unwrap()),
        record.to_string(),
    );
}

async fn channel(channels: &FakeReleaseChannels, name: &str, major: u16, follow_newest: bool) {
    channels
        .create(
            NewReleaseChannel {
                name: ChannelName::try_new(name).unwrap(),
                major: RuntimeMajor::try_new(major.into()).unwrap(),
                settings: ChannelSettings {
                    follow_newest,
                    ..ChannelSettings::default()
                },
            },
            now(),
        )
        .await
        .unwrap();
}

fn stage_calls(fleet: &FakeFleet) -> Vec<String> {
    fleet
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|call| call.starts_with("stage "))
        .cloned()
        .collect()
}

#[tokio::test]
async fn with_no_channels_no_host_stages_anything() {
    let operator = two_host_operator().await;
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.0.0");

    let pass = operator
        .stage_channel_images(&FakeReleaseChannels::default(), &catalog)
        .await
        .unwrap();

    assert_eq!(pass.wanted, 0);
    assert!(stage_calls(&operator.fleet.microvm).is_empty());
}

#[tokio::test]
async fn a_following_channels_newest_image_is_staged_then_becomes_its_target() {
    let operator = two_host_operator().await;
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.4.0");
    // Newer, but its agents take another runtime major.
    release(&catalog, "1.1.0", "3.0.0");
    let channels = FakeReleaseChannels::default();
    channel(&channels, "main", 2, true).await;
    let main = ChannelName::try_new("main").unwrap();
    operator
        .fleet
        .microvm
        .staged_by_image
        .lock()
        .unwrap()
        .insert("macro-box/1.0.0".to_owned(), StagedImage::Absent);

    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();

    assert_eq!(
        (pass.wanted, pass.hosts, pass.staged, pass.promoted),
        (1, 1, 1, 0)
    );
    assert_eq!(
        stage_calls(&operator.fleet.microvm),
        vec!["stage macro-box/1.0.0"]
    );
    // The home host has no host agent: it holds no image files.
    assert!(stage_calls(&operator.fleet.home).is_empty());
    let stored = channels.get(&main).await.unwrap().unwrap();
    assert_eq!(stored.image_candidate, Some(Version::new(1, 0, 0)));
    assert_eq!(stored.image_target, None);

    // Still staging: nothing changes and nothing is asked again.
    operator
        .fleet
        .microvm
        .staged_by_image
        .lock()
        .unwrap()
        .insert("macro-box/1.0.0".to_owned(), StagedImage::Staging);
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert_eq!((pass.staged, pass.promoted), (0, 0));

    // Held with its files: the candidate is the target.
    operator
        .fleet
        .microvm
        .staged_by_image
        .lock()
        .unwrap()
        .insert(
            "macro-box/1.0.0".to_owned(),
            StagedImage::Ready(Some(files())),
        );
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert_eq!(pass.promoted, 1);
    let stored = channels.get(&main).await.unwrap().unwrap();
    assert_eq!(stored.image_target, Some(Version::new(1, 0, 0)));
    assert_eq!(stored.image_candidate, None);
    assert_eq!(stage_calls(&operator.fleet.microvm).len(), 1);
}

#[tokio::test]
async fn with_no_admitting_host_an_image_candidate_stays_the_candidate() {
    let operator = two_host_operator().await;
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.0.0");
    let channels = FakeReleaseChannels::default();
    channel(&channels, "stable", 2, false).await;
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .set_image_candidate(&stable, &Version::new(1, 0, 0), now())
        .await
        .unwrap();

    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();

    // With no admitting Firecracker host, nothing proves the candidate is
    // held anywhere: it stays the candidate.
    assert_eq!((pass.hosts, pass.promoted), (0, 0));
    assert!(stage_calls(&operator.fleet.microvm).is_empty());
    let stored = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(stored.image_candidate, Some(Version::new(1, 0, 0)));
    assert_eq!(stored.image_target, None);
}

#[tokio::test]
async fn a_new_host_starts_admitting_only_once_it_holds_every_channel_image() {
    let operator = two_host_operator().await;
    // A host row added by hand: not yet confirmed to hold the images.
    operator
        .repo
        .awaiting_images
        .lock()
        .unwrap()
        .push((MICROVM, now()));
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.0.0");
    release(&catalog, "1.0.1", "2.0.0");
    let channels = FakeReleaseChannels::default();
    channel(&channels, "stable", 2, false).await;
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .set_image_candidate(&stable, &Version::new(1, 0, 0), now())
        .await
        .unwrap();
    channels
        .promote_image_candidate(&stable, &Version::new(1, 0, 0), now())
        .await
        .unwrap();
    channels
        .set_image_candidate(&stable, &Version::new(1, 0, 1), now())
        .await
        .unwrap();
    let staged = |image: &str, state: StagedImage| {
        operator
            .fleet
            .microvm
            .staged_by_image
            .lock()
            .unwrap()
            .insert(image.to_owned(), state);
    };
    staged("macro-box/1.0.0", StagedImage::Absent);
    staged("macro-box/1.0.1", StagedImage::Absent);

    // Both the target and the candidate are staged; the host stays closed.
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert_eq!((pass.awaiting, pass.opened, pass.staged), (1, 0, 2));
    assert_eq!(
        stage_calls(&operator.fleet.microvm),
        vec!["stage macro-box/1.0.0", "stage macro-box/1.0.1"]
    );

    // The target alone is not enough.
    staged("macro-box/1.0.0", StagedImage::Ready(Some(files())));
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert_eq!((pass.awaiting, pass.opened), (1, 0));
    assert_eq!(operator.repo.awaiting_images.lock().unwrap().len(), 1);

    // Holding both, it opens. It did not admit yet, so the candidate waits
    // for the next pass, when the host counts as admitting.
    staged("macro-box/1.0.1", StagedImage::Ready(Some(files())));
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert_eq!((pass.opened, pass.promoted), (1, 0));
    assert!(operator.repo.awaiting_images.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_new_host_with_no_channel_images_to_hold_opens_at_once() {
    let operator = two_host_operator().await;
    operator
        .repo
        .awaiting_images
        .lock()
        .unwrap()
        .push((MICROVM, now()));

    let pass = operator
        .stage_channel_images(
            &FakeReleaseChannels::default(),
            &FakeReleaseCatalog::default(),
        )
        .await
        .unwrap();

    assert_eq!((pass.awaiting, pass.opened), (1, 1));
    assert!(operator.repo.awaiting_images.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_paused_channel_keeps_its_image_candidate_while_hosts_still_hold_its_images() {
    let operator = two_host_operator().await;
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.0.0");
    release(&catalog, "1.0.1", "2.0.0");
    let channels = FakeReleaseChannels::default();
    channel(&channels, "main", 2, true).await;
    let main = ChannelName::try_new("main").unwrap();
    channels
        .set_image_candidate(&main, &Version::new(1, 0, 0), now())
        .await
        .unwrap();
    channels
        .pause(&main, &PauseReason::try_new("a rollback").unwrap(), now())
        .await
        .unwrap();
    operator
        .fleet
        .microvm
        .staged_by_image
        .lock()
        .unwrap()
        .insert(
            "macro-box/1.0.0".to_owned(),
            StagedImage::Ready(Some(files())),
        );

    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();

    // Not moved to 1.0.1 and not promoted, but its candidate stays staged.
    assert_eq!((pass.wanted, pass.promoted), (1, 0));
    let stored = channels.get(&main).await.unwrap().unwrap();
    assert_eq!(stored.image_candidate, Some(Version::new(1, 0, 0)));
    assert_eq!(stored.image_target, None);
}

#[tokio::test]
async fn an_image_missing_from_the_catalog_keeps_only_hosts_that_stage_images_closed() {
    let operator = two_host_operator().await;
    // The home host (Docker, no host agent) and the Firecracker row both
    // await the images.
    operator
        .repo
        .awaiting_images
        .lock()
        .unwrap()
        .extend([(HOST, now()), (MICROVM, now())]);
    let catalog = FakeReleaseCatalog::default();
    let channels = FakeReleaseChannels::default();
    channel(&channels, "stable", 2, false).await;
    // Not in the catalog.
    channels
        .set_image_candidate(
            &ChannelName::try_new("stable").unwrap(),
            &Version::new(9, 9, 9),
            now(),
        )
        .await
        .unwrap();

    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();

    assert_eq!((pass.awaiting, pass.opened), (2, 1));
    assert_eq!(
        *operator.repo.awaiting_images.lock().unwrap(),
        vec![(MICROVM, now())]
    );
}

const BROKEN: HostId = HostId::new(Uuid::from_u128(0x0bad));

#[tokio::test]
async fn a_host_whose_fleet_fails_is_left_out_and_holds_back_promotion() {
    let mut operator = two_host_operator().await;
    operator.fleet.broken = Some(BROKEN);
    operator.repo.other_hosts.lock().unwrap().push(HostRecord {
        id: BROKEN,
        name: HostName::try_new("microvm-2").unwrap(),
        connection: Some(HostConnection {
            endpoint: "https://10.0.0.3:8443".parse().unwrap(),
            server_certificate_pem: "pinned".to_owned(),
        }),
        max_concurrent_starts: 1,
    });
    // The broken host admits; the working one is new.
    operator.repo.other_admitting.lock().unwrap().push(BROKEN);
    operator
        .repo
        .awaiting_images
        .lock()
        .unwrap()
        .push((MICROVM, now()));
    let catalog = FakeReleaseCatalog::default();
    release(&catalog, "1.0.0", "2.0.0");
    let channels = FakeReleaseChannels::default();
    channel(&channels, "stable", 2, false).await;
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .set_image_candidate(&stable, &Version::new(1, 0, 0), now())
        .await
        .unwrap();
    operator
        .fleet
        .microvm
        .staged_by_image
        .lock()
        .unwrap()
        .insert(
            "macro-box/1.0.0".to_owned(),
            StagedImage::Ready(Some(files())),
        );

    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();

    // The new host still opens; the admitting host that can't be asked
    // holds the candidate back.
    assert_eq!((pass.opened, pass.promoted), (1, 0));
    let stored = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(stored.image_candidate, Some(Version::new(1, 0, 0)));
}

#[tokio::test]
async fn a_waiting_host_another_control_plane_drives_is_left_closed() {
    let operator = two_host_operator().await;
    // No connection: the fake fleets drive no such row, and it is not home.
    let elsewhere = HostId::new(Uuid::from_u128(0x0e15));
    operator.repo.other_hosts.lock().unwrap().push(HostRecord {
        id: elsewhere,
        name: HostName::try_new("elsewhere-1").unwrap(),
        connection: None,
        max_concurrent_starts: 1,
    });
    operator
        .repo
        .awaiting_images
        .lock()
        .unwrap()
        .push((elsewhere, now()));

    let pass = operator
        .stage_channel_images(
            &FakeReleaseChannels::default(),
            &FakeReleaseCatalog::default(),
        )
        .await
        .unwrap();

    assert_eq!((pass.awaiting, pass.opened), (0, 0));
    assert_eq!(operator.repo.awaiting_images.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn new_computers_need_a_default_channel_with_an_image_target() {
    use crate::domain::image::{ChannelImage, GuestImage};
    use crate::domain::operator::channel_images::default_channel_image;

    let channels = FakeReleaseChannels::default();
    assert_eq!(
        default_channel_image(&channels).await.unwrap(),
        ChannelImage::NoChannel
    );

    // A channel that is not the default does not count.
    channel(&channels, "canary", 1, false).await;
    let canary = ChannelName::try_new("canary").unwrap();
    let image = Version::new(1, 0, 2);
    channels
        .set_image_candidate(&canary, &image, now())
        .await
        .unwrap();
    channels
        .promote_image_candidate(&canary, &image, now())
        .await
        .unwrap();
    assert_eq!(
        default_channel_image(&channels).await.unwrap(),
        ChannelImage::NoChannel
    );

    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
            },
            now(),
        )
        .await
        .unwrap();
    let missing = default_channel_image(&channels).await.unwrap();
    assert_eq!(missing, ChannelImage::NoTarget(stable.clone()));
    assert!(missing.to_string().contains("promote-image"), "{missing}");

    channels
        .set_image_candidate(&stable, &image, now())
        .await
        .unwrap();
    channels
        .promote_image_candidate(&stable, &image, now())
        .await
        .unwrap();
    assert_eq!(
        default_channel_image(&channels).await.unwrap(),
        ChannelImage::Target(GuestImage::try_new("macro-box/1.0.2").unwrap())
    );
}

/// Every event this thread logs, as `message field=value …`.
#[derive(Clone, Default)]
struct Events(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Events {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        use tracing_subscriber::layer::SubscriberExt;
        // Keep every callsite's interest live across tests (see the rollout
        // tests' `Pages`).
        static SHARED: std::sync::OnceLock<tracing::Dispatch> = std::sync::OnceLock::new();
        SHARED.get_or_init(|| tracing::Dispatch::new(tracing_subscriber::registry()));
        let events = Self::default();
        let guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(events.clone()));
        (events, guard)
    }

    fn matching(&self, needle: &str) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.contains(needle))
            .cloned()
            .collect()
    }
}

struct Fields(String);

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Events {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut fields = Fields(String::new());
        event.record(&mut fields);
        self.0.lock().unwrap().push(fields.0);
    }
}

#[tokio::test]
async fn without_a_default_image_the_check_logs_one_error_and_does_not_fail() {
    use crate::domain::image::ChannelImage;
    use crate::domain::operator::channel_images::check_default_channel_image;

    let channels = FakeReleaseChannels::default();
    let (events, _guard) = Events::capture();

    assert_eq!(
        check_default_channel_image(&channels).await.unwrap(),
        ChannelImage::NoChannel
    );

    let missing = events.matching("computers.default_channel_image_missing=true");
    assert_eq!(missing.len(), 1, "{missing:?}");
}

#[tokio::test]
async fn an_operator_sets_a_released_image_as_the_target_at_once_and_it_is_audited() {
    use crate::domain::operator::channel_images::{SetImageError, set_image_target};

    let channels = FakeReleaseChannels::default();
    let catalog = FakeReleaseCatalog::default();
    channel(&channels, "stable", 1, false).await;
    let stable = ChannelName::try_new("stable").unwrap();
    release(&catalog, "1.0.2", "1.4.0");
    release(&catalog, "2.0.0", "2.0.0");
    let (events, _guard) = Events::capture();

    // A version the catalog does not have is refused, and nothing is written.
    assert!(matches!(
        set_image_target(&channels, &catalog, &stable, &Version::new(1, 0, 9), "ops-a", now()).await,
        Err(SetImageError::NotReleased(version)) if version == Version::new(1, 0, 9)
    ));
    // So is an image baking another runtime major than the channel's.
    assert!(matches!(
        set_image_target(
            &channels,
            &catalog,
            &stable,
            &Version::new(2, 0, 0),
            "ops-a",
            now()
        )
        .await,
        Err(SetImageError::WrongRuntimeMajor { .. })
    ));
    assert_eq!(
        channels.get(&stable).await.unwrap().unwrap().image_target,
        None
    );
    assert!(events.matching("release_channel.image_set=true").is_empty());

    let set = set_image_target(
        &channels,
        &catalog,
        &stable,
        &Version::new(1, 0, 2),
        "ops-a",
        now(),
    )
    .await
    .unwrap();
    assert_eq!(set.image_target, Some(Version::new(1, 0, 2)));
    assert_eq!(set.image_candidate, None);

    let audit = events.matching("release_channel.image_set=true");
    assert_eq!(audit.len(), 1, "{audit:?}");
    // Who set it is stored, not logged.
    assert!(!audit[0].contains("ops-a"), "{}", audit[0]);
    assert_eq!(
        set.image_target_set,
        Some(crate::domain::release_channel::ImageTargetSet {
            by: "ops-a".to_owned(),
            at: now(),
        })
    );
    assert!(audit[0].contains("channel=stable"), "{}", audit[0]);
    assert!(audit[0].contains("from=none"), "{}", audit[0]);
    assert!(audit[0].contains("to=1.0.2"), "{}", audit[0]);
}

#[tokio::test]
async fn each_pass_reports_a_missing_default_image_until_one_is_set() {
    let operator = two_host_operator().await;
    let catalog = FakeReleaseCatalog::default();
    let channels = FakeReleaseChannels::default();
    let missing = "computers.default_channel_image_missing=true";

    // Only the home host, which runs local builds: nothing to report.
    let (events, guard) = Events::capture();
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert!(!pass.default_image_missing);
    assert!(events.matching(missing).is_empty());
    drop(guard);

    // A Firecracker host and no default channel: every pass reports it.
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    let (events, guard) = Events::capture();
    for _ in 0..2 {
        let pass = operator
            .stage_channel_images(&channels, &catalog)
            .await
            .unwrap();
        assert!(pass.default_image_missing);
    }
    assert_eq!(events.matching(missing).len(), 2);
    drop(guard);

    // Once the default channel has an image target, it stops.
    channels
        .create(
            NewReleaseChannel {
                name: ChannelName::try_new("stable").unwrap(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
            },
            now(),
        )
        .await
        .unwrap();
    channels
        .set_image_target(
            &ChannelName::try_new("stable").unwrap(),
            &Version::new(1, 0, 2),
            "ops-a",
            now(),
        )
        .await
        .unwrap();
    let (events, _guard) = Events::capture();
    let pass = operator
        .stage_channel_images(&channels, &catalog)
        .await
        .unwrap();
    assert!(!pass.default_image_missing);
    assert!(events.matching(missing).is_empty());
}
