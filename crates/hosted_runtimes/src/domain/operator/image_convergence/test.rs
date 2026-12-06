use std::sync::Mutex;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::*;
use crate::domain::fakes::{FakeError, FakeImageCatalog, FakeImageFileUrls, FixedClock, now};
use crate::domain::ids::ComputerId;
use crate::domain::image_admin::{
    Actor, Convergence, DesiredImage, ImageFamily, ImageRelease, OpenUpgrade, SourceSha,
};
use crate::domain::image_upgrade::{
    ComputerUpgrade, ImageFile, ImageFileName, ImageFiles, ImageUpgrade, ImageVersion, Sha256,
    UpgradeId, UpgradeState,
};

/// Records each upgrade asked for; refuses as `refusal` says.
#[derive(Default)]
struct RecordingUpgrades {
    asked: Mutex<Vec<NewImageUpgrade>>,
    refusal: Mutex<Option<StartUpgradeError>>,
}

impl ImageUpgrades for RecordingUpgrades {
    type Err = FakeError;

    async fn create_upgrade(
        &self,
        upgrade: &NewImageUpgrade,
        files: &ImageFiles,
        now: DateTime<Utc>,
    ) -> Result<Result<ImageUpgrade, StartUpgradeError>, FakeError> {
        self.asked.lock().unwrap().push(upgrade.clone());
        if let Some(refusal) = self.refusal.lock().unwrap().clone() {
            return Ok(Err(refusal));
        }
        Ok(Ok(ImageUpgrade {
            id: UpgradeId::generate(),
            image: upgrade.image.clone(),
            files: files.clone(),
            sources: Some(upgrade.sources.clone()),
            batch_size: upgrade.batch_size,
            idle_deadline_at: now + upgrade.idle_wait,
            reconnect_timeout: upgrade.reconnect_timeout,
            state: UpgradeState::Staging,
            error: None,
            created_by: upgrade.created_by.clone(),
            created_at: now,
        }))
    }

    async fn agent_computers(&self) -> Result<Vec<ComputerId>, FakeError> {
        Ok(Vec::new())
    }

    async fn lease_upgrade(
        &self,
        _holder: Uuid,
        _now: DateTime<Utc>,
        _until: DateTime<Utc>,
    ) -> Result<Option<(ImageUpgrade, Vec<ComputerUpgrade>)>, FakeError> {
        Ok(None)
    }

    async fn upgrade(
        &self,
        _id: UpgradeId,
    ) -> Result<Option<(ImageUpgrade, Vec<ComputerUpgrade>)>, FakeError> {
        Ok(None)
    }

    async fn update_upgrade(
        &self,
        _holder: Uuid,
        _upgrade: &ImageUpgrade,
        _finished: bool,
        _now: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        Ok(true)
    }

    async fn update_computer_upgrade(
        &self,
        _holder: Uuid,
        _computer: &ComputerUpgrade,
        _now: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        Ok(true)
    }
}

type Pass = ImageConvergence<FakeImageCatalog, RecordingUpgrades, FakeImageFileUrls, FixedClock>;

const REGULAR: &str = "macro-box/2026-12-04a";
const AGENT: &str = "macro-box-agent/2026-12-04a";

fn version(version: &str) -> ImageVersion {
    ImageVersion::try_new(version).unwrap()
}

fn computer(id: u128) -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(id))
}

/// Both families desired and published, nothing counted yet.
fn pass() -> Pass {
    let catalog = FakeImageCatalog::default();
    for (family, image) in [(ImageFamily::Regular, REGULAR), (ImageFamily::Agent, AGENT)] {
        catalog.releases.lock().unwrap().push(ImageRelease {
            version: version(image),
            source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
            files: ImageFiles::try_new(
                [
                    ImageFileName::Vmlinux,
                    ImageFileName::RootfsExt4,
                    ImageFileName::BootArgs,
                ]
                .into_iter()
                .map(|name| ImageFile {
                    name,
                    sha256: Sha256::try_new(&"a".repeat(64)).unwrap(),
                    bytes: 7,
                })
                .collect(),
            )
            .unwrap(),
            published_by: Actor::try_new("ci").unwrap(),
            published_at: now(),
            staged: true,
        });
        catalog.desired.lock().unwrap().insert(
            family,
            DesiredImage {
                family,
                version: version(image),
                set_by: Actor::try_new("ci").unwrap(),
                set_at: now(),
            },
        );
    }
    ImageConvergence::new(
        catalog,
        RecordingUpgrades::default(),
        FakeImageFileUrls,
        FixedClock,
    )
}

fn drift(pass: &Pass, family: ImageFamily, due: Vec<ComputerId>) {
    pass.catalog.convergence.lock().unwrap().insert(
        family,
        Convergence {
            converged: 1,
            drifted: u32::try_from(due.len()).unwrap(),
            due,
        },
    );
}

#[tokio::test]
async fn converged_families_start_nothing() {
    let pass = pass();

    pass.pass().await.unwrap();

    assert!(pass.upgrades.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn due_computers_get_one_upgrade_to_their_familys_image_with_presigned_files() {
    let pass = pass();
    drift(&pass, ImageFamily::Agent, vec![computer(1), computer(2)]);

    pass.pass().await.unwrap();

    let asked = pass.upgrades.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    let upgrade = &asked[0];
    assert_eq!(upgrade.image, version(AGENT));
    assert_eq!(upgrade.computers, vec![computer(1), computer(2)]);
    assert_eq!(upgrade.batch_size, BATCH_SIZE);
    assert_eq!(upgrade.created_by, CREATED_BY);
    assert_eq!(upgrade.sources.len(), 3);
    for source in &upgrade.sources {
        assert!(
            source
                .url
                .expose()
                .contains(&format!("firecracker-images/{AGENT}/")),
            "{}",
            source.url.expose()
        );
    }
    // A computer that failed within the retry delay is not due.
    let catalog_asked = pass.catalog.asked.lock().unwrap();
    assert!(
        catalog_asked.iter().all(
            |(_, retry_after, limit)| *retry_after == now() - RETRY_DELAY
                && usize::from(*limit) == MAX_COMPUTERS
        )
    );
}

#[tokio::test]
async fn one_family_at_a_time_the_first_with_due_computers() {
    let pass = pass();
    drift(&pass, ImageFamily::Regular, vec![computer(1)]);
    drift(&pass, ImageFamily::Agent, vec![computer(2)]);

    pass.pass().await.unwrap();

    let asked = pass.upgrades.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].image, version(REGULAR));
}

#[tokio::test]
async fn nothing_starts_while_an_upgrade_is_under_way() {
    let pass = pass();
    drift(&pass, ImageFamily::Agent, vec![computer(1)]);
    *pass.catalog.open_upgrade.lock().unwrap() = Some(OpenUpgrade {
        id: Uuid::from_u128(9),
        image: version(AGENT),
        state: UpgradeState::Rolling,
        computers: 4,
        finished: 1,
    });

    pass.pass().await.unwrap();

    assert!(pass.upgrades.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_start_another_replica_won_is_not_an_error() {
    let pass = pass();
    drift(&pass, ImageFamily::Agent, vec![computer(1)]);
    *pass.upgrades.refusal.lock().unwrap() = Some(StartUpgradeError::AnotherUnderWay);

    pass.pass().await.unwrap();

    assert_eq!(pass.upgrades.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_release_no_upgrade_staged_is_staged_first_with_no_computers() {
    let pass = pass();
    drift(&pass, ImageFamily::Agent, vec![computer(1)]);
    let mut release = pass.catalog.releases.lock().unwrap()[0].clone();
    release.version = version("macro-box/2026-12-05a");
    release.staged = false;
    pass.catalog.releases.lock().unwrap().push(release);

    pass.pass().await.unwrap();

    let asked = pass.upgrades.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].image, version("macro-box/2026-12-05a"));
    assert!(asked[0].computers.is_empty());
    assert_eq!(asked[0].sources.len(), 3);
    // A staging that failed is retried only after the delay.
    assert_eq!(
        *pass.catalog.unstaged_asked.lock().unwrap(),
        vec![now() - RETRY_DELAY]
    );
}
