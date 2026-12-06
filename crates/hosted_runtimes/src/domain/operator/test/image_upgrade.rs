//! A whole image upgrade through the operator's upgrade pass, with a fake
//! host whose system disk replacement answers at once.

use super::host_scope::{MICROVM, TwoHosts, two_host_operator};
use super::*;
use crate::domain::image::GuestImages;
use crate::domain::image_upgrade::{
    ComputerUpgradeState, GoldenDeletion, GoldenState, HostGolden, HostImageError, HostImages,
    ImageFile, ImageFileName, ImageSource, ImageVersion, NewImageUpgrade, Sha256, SourceUrl,
    StagedImage, StartUpgradeError, SystemDiskState, UpgradeState,
};
use crate::domain::lifecycle::Phase;
use crate::domain::moves::ComputerMoves;
use crate::domain::ports::ComputersInUseFuture;
use crate::domain::spec::ComputerResources;

const NEW_IMAGE: &str = "macro-box/2026-11-24a";

impl HostImageError for FakeFleetError {
    fn is_golden_not_ready(&self) -> bool {
        matches!(self, Self::GoldenNotReady)
    }

    fn is_refused(&self) -> bool {
        matches!(self, Self::Rejected)
    }
}

impl FakeFleet {
    fn disk_of(&self, computer_id: ComputerId) -> (String, Option<String>, bool) {
        self.system_disks
            .lock()
            .unwrap()
            .entry(computer_id)
            .or_insert_with(|| (BASE_IMAGE.to_owned(), None, true))
            .clone()
    }

    fn state_of_disk(&self, computer_id: ComputerId) -> SystemDiskState {
        let (image, previous, running) = self.disk_of(computer_id);
        SystemDiskState {
            image: GuestImage::try_new(&image).unwrap(),
            previous_image: previous.map(|image| GuestImage::try_new(&image).unwrap()),
            running,
        }
    }

    fn next_golden(&self) -> GoldenState {
        let mut goldens = self.goldens.lock().unwrap();
        if goldens.len() > 1 {
            goldens.remove(0)
        } else {
            goldens.first().cloned().unwrap_or(GoldenState::Ready)
        }
    }

    fn listed(&self, list: &Mutex<Vec<String>>, image: &GuestImage) -> bool {
        list.lock().unwrap().contains(&image.as_str().to_owned())
    }
}

/// Like the host agent: the current image is a no-op, the previous one
/// swaps back, a new one needs its golden; a disk that does not boot leaves
/// the computer stopped on it.
impl HostImages for FakeFleet {
    type Err = FakeFleetError;

    async fn stage_image(
        &self,
        image: &ImageVersion,
        sources: &[ImageSource],
    ) -> Result<StagedImage, FakeFleetError> {
        assert_eq!(sources.len(), 3);
        self.calls.lock().unwrap().push(format!("stage {image}"));
        {
            let mut failures = self.stage_failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(FakeFleetError::Unavailable);
            }
        }
        Ok(StagedImage::Staging)
    }

    async fn staged_image(&self, _image: &ImageVersion) -> Result<StagedImage, FakeFleetError> {
        let mut staged = self.staged.lock().unwrap();
        Ok(if staged.len() > 1 {
            staged.remove(0)
        } else {
            staged.first().cloned().unwrap_or(StagedImage::Staging)
        })
    }

    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        image: &GuestImage,
    ) -> Result<SystemDiskState, FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("replace {computer_id} {}", image.as_str()));
        let (current, previous, running) = self.disk_of(computer_id);
        if current == image.as_str() {
            return Ok(self.state_of_disk(computer_id));
        }
        let going_back = previous.as_deref() == Some(image.as_str());
        if !going_back {
            if self.listed(&self.refused_images, image) {
                return Err(FakeFleetError::Rejected);
            }
            if self.listed(&self.building_images, image) {
                return Err(FakeFleetError::GoldenNotReady);
            }
        }
        if self.listed(&self.put_back_images, image) {
            self.system_disks
                .lock()
                .unwrap()
                .insert(computer_id, (current, previous, false));
            return Err(FakeFleetError::Unavailable);
        }
        let boots = !self.listed(&self.broken_images, image);
        self.system_disks.lock().unwrap().insert(
            computer_id,
            (image.as_str().to_owned(), Some(current), running && boots),
        );
        if running && !boots {
            return Err(FakeFleetError::Unavailable);
        }
        Ok(self.state_of_disk(computer_id))
    }

    async fn system_disk(
        &self,
        computer_id: ComputerId,
    ) -> Result<SystemDiskState, FakeFleetError> {
        Ok(self.state_of_disk(computer_id))
    }

    async fn golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, FakeFleetError> {
        self.calls.lock().unwrap().push(format!(
            "golden {image} {}/{}",
            shape.vcpus.get(),
            shape.memory_gib.get()
        ));
        Ok(self.next_golden())
    }

    async fn build_golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, FakeFleetError> {
        self.calls.lock().unwrap().push(format!(
            "build golden {image} {}/{}",
            shape.vcpus.get(),
            shape.memory_gib.get()
        ));
        if self.listed(&self.missing_images, image) {
            return Err(FakeFleetError::Rejected);
        }
        Ok(self.next_golden())
    }

    async fn goldens(&self) -> Result<Vec<HostGolden>, FakeFleetError> {
        Ok(self.host_goldens.lock().unwrap().clone())
    }

    async fn delete_golden(&self, golden: &HostGolden) -> Result<GoldenDeletion, FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("delete golden {}", golden.image));
        let mut goldens = self.host_goldens.lock().unwrap();
        if goldens
            .iter()
            .any(|each| each.image == golden.image && (each.clones > 0 || each.computers > 0))
        {
            return Ok(GoldenDeletion::InUse);
        }
        goldens.retain(|each| each.image != golden.image);
        Ok(GoldenDeletion::Deleted)
    }
}

/// Computers in use: the ones listed.
struct InUse(Mutex<Vec<ComputerId>>);

impl crate::domain::ports::ComputersInUse for InUse {
    fn in_use<'a>(&'a self, candidates: &'a [ComputerId]) -> ComputersInUseFuture<'a> {
        let busy: std::collections::HashSet<ComputerId> = candidates
            .iter()
            .filter(|id| self.0.lock().unwrap().contains(id))
            .copied()
            .collect();
        Box::pin(async move { Ok(busy) })
    }
}

type Operator = ComputerOperator<FakeRepo, TwoHosts, FakeHarnesses, FixedClock, FakeSetupNotices>;

fn file(name: ImageFileName) -> ImageFile {
    ImageFile {
        name,
        sha256: Sha256::try_new(&"b".repeat(64)).unwrap(),
        bytes: 7,
    }
}

fn files() -> Vec<ImageFile> {
    vec![
        file(ImageFileName::Vmlinux),
        file(ImageFileName::RootfsExt4),
        file(ImageFileName::BootArgs),
    ]
}

fn request(computers: Vec<ComputerId>, batch_size: u8) -> NewImageUpgrade {
    NewImageUpgrade {
        image: ImageVersion::try_new(NEW_IMAGE).unwrap(),
        sources: files()
            .into_iter()
            .map(|file| ImageSource {
                url: SourceUrl::try_new(&format!("https://bucket/{}.zst", file.name)).unwrap(),
                file,
            })
            .collect(),
        computers,
        batch_size,
        idle_wait: Duration::minutes(30),
        reconnect_timeout: Duration::minutes(10),
        created_by: "https://github.com/macro-inc/macro/actions/runs/1".to_owned(),
    }
}

/// A running computer with macrod connected on the home host, on the old
/// image.
async fn running(operator: &Operator, n: u128) -> ComputerId {
    let id = ComputerId::new_from_uuid(Uuid::from_u128(n));
    operator
        .repo
        .reserve(
            NewReservation {
                id,
                team_id: TEAM,
                purchase_key: crate::domain::models::PurchaseKey::try_new(format!("buy-{n}"))
                    .unwrap(),
                name: ComputerName::try_new("Ada").unwrap(),
                resources: crate::domain::spec::ComputerResources {
                    vcpus: crate::domain::spec::Vcpus::new(4),
                    memory_gib: crate::domain::spec::MemoryGib::new(8),
                    disk_gib: crate::domain::spec::DiskGib::new(100),
                },
                catalog_entry: crate::domain::spec::CatalogEntryId::try_new(
                    "standard@2026-11".to_owned(),
                )
                .unwrap(),
                created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
                provision_traceparent: None,
                agent: None,
            },
            now(),
            now() + Duration::minutes(15),
        )
        .await
        .unwrap();
    operator
        .repo
        .convert_reservation(id, now())
        .await
        .unwrap()
        .unwrap();
    let mut computers = operator.repo.computers.lock().unwrap();
    let computer = computers.get_mut(&id).unwrap();
    computer.state.phase = Phase::Running;
    computer.state.daemon_connected = true;
    computer.image = Some(GuestImage::try_new(BASE_IMAGE).unwrap());
    id
}

async fn upgrade_operator(in_use: Vec<ComputerId>) -> Operator {
    two_host_operator()
        .await
        .with_computers_in_use(std::sync::Arc::new(InUse(Mutex::new(in_use))))
}

/// The home host holds the image's files from now on.
fn staged_everywhere(operator: &Operator) {
    *operator.fleet.home.staged.lock().unwrap() = vec![StagedImage::Ready(Some(files()))];
}

/// Stage the image (the first pass asks the host, the second sees it
/// staged), then run the first rolling pass.
async fn stage_and_roll(operator: &Operator) {
    staged_everywhere(operator);
    for _ in 0..2 {
        operator.advance_image_upgrade().await.unwrap();
    }
    assert_eq!(upgrade_state(operator).0, UpgradeState::Rolling);
    operator.advance_image_upgrade().await.unwrap();
}

fn state_of(operator: &Operator, id: ComputerId) -> ComputerUpgradeState {
    operator.repo.image_upgrades.lock().unwrap()[0]
        .computers
        .iter()
        .find(|computer| computer.computer_id == id)
        .unwrap()
        .state
}

fn upgrade_state(operator: &Operator) -> (UpgradeState, bool) {
    let stored = &operator.repo.image_upgrades.lock().unwrap()[0];
    (stored.upgrade.state, stored.finished)
}

fn image_of(operator: &Operator, id: ComputerId) -> String {
    operator.repo.computers.lock().unwrap()[&id]
        .image
        .as_ref()
        .unwrap()
        .as_str()
        .to_owned()
}

/// Move every computer under way past its reconnect timeout.
fn time_out(operator: &Operator) {
    for computer in &mut operator.repo.image_upgrades.lock().unwrap()[0].computers {
        if computer.state.holds_computer() {
            computer.phase_started_at = Some(now() - Duration::minutes(11));
        }
    }
}

#[tokio::test]
async fn a_staged_image_reaches_an_idle_computer_which_counts_once_macrod_connects() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();

    // Staging: the host is asked once, then polled until it holds the files.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(operator.fleet.home.logged(&format!("stage {NEW_IMAGE}")), 1);
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Staging);
    assert_eq!(operator.fleet.home.logged("replace"), 0);
    staged_everywhere(&operator);
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Rolling);
    assert!(
        operator.repo.image_upgrades.lock().unwrap()[0]
            .upgrade
            .sources
            .is_none()
    );

    // Rolling: the computer gets its new disk and waits for macrod, held.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {NEW_IMAGE}")),
        1
    );
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
    assert!(operator.repo.held(id).await.unwrap());
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);

    operator
        .repo
        .apply(id, Event::MacrodConnected, now())
        .await
        .unwrap();
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Upgraded);
    assert_eq!(image_of(&operator, id), NEW_IMAGE);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Done, true));
    assert!(!operator.repo.held(id).await.unwrap());
    let row = operator.repo.image_upgrades.lock().unwrap()[0].computers[0].clone();
    assert_eq!(row.old_image.unwrap().as_str(), BASE_IMAGE);
}

#[tokio::test]
async fn no_macrod_after_the_boot_rolls_that_computer_back_and_pauses_the_upgrade() {
    let operator = upgrade_operator(vec![]).await;
    let first = running(&operator, 1).await;
    let second = running(&operator, 2).await;
    operator
        .start_image_upgrade(&request(vec![first, second], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    assert_eq!(state_of(&operator, first), ComputerUpgradeState::Verifying);

    time_out(&operator);
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        state_of(&operator, first),
        ComputerUpgradeState::RollingBack
    );
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {first} {BASE_IMAGE}")),
        1
    );
    assert_eq!(operator.fleet.home.logged(&format!("start {first}")), 1);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Paused, false));

    operator
        .repo
        .apply(first, Event::MacrodConnected, now())
        .await
        .unwrap();
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, first), ComputerUpgradeState::RolledBack);
    assert_eq!(image_of(&operator, first), BASE_IMAGE);
    // No further batch: the second computer was never touched.
    assert_eq!(state_of(&operator, second), ComputerUpgradeState::Waiting);
    assert_eq!(operator.fleet.home.logged(&format!("replace {second}")), 0);
    let (state, finished) = upgrade_state(&operator);
    assert_eq!((state, finished), (UpgradeState::Paused, true));
    assert!(
        operator.repo.image_upgrades.lock().unwrap()[0]
            .upgrade
            .error
            .as_deref()
            .unwrap()
            .contains("daemon did not connect")
    );
}

#[tokio::test]
async fn a_failed_boot_rolls_back_at_once() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .fleet
        .home
        .broken_images
        .lock()
        .unwrap()
        .push(NEW_IMAGE.to_owned());
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;

    assert_eq!(state_of(&operator, id), ComputerUpgradeState::RollingBack);
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {BASE_IMAGE}")),
        1
    );
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Paused);
}

#[tokio::test]
async fn a_computer_in_use_waits_and_is_skipped_at_the_deadline_never_forced() {
    let busy_id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let operator = upgrade_operator(vec![busy_id]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Waiting);

    operator.repo.image_upgrades.lock().unwrap()[0]
        .upgrade
        .idle_deadline_at = now();
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Skipped);
    assert_eq!(operator.fleet.home.logged("replace"), 0);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Done, true));
}

#[tokio::test]
async fn a_computer_whose_daemon_is_gone_is_upgraded_but_one_in_use_still_waits() {
    let busy_id = ComputerId::new_from_uuid(Uuid::from_u128(2));
    let operator = upgrade_operator(vec![busy_id]).await;
    let idle = running(&operator, 1).await;
    let busy = running(&operator, 2).await;
    for id in [idle, busy] {
        operator
            .repo
            .computers
            .lock()
            .unwrap()
            .get_mut(&id)
            .unwrap()
            .state
            .daemon_connected = false;
    }
    operator
        .start_image_upgrade(&request(vec![idle, busy], 2))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;

    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {idle} {NEW_IMAGE}")),
        1
    );
    assert_eq!(state_of(&operator, idle), ComputerUpgradeState::Verifying);
    assert_eq!(state_of(&operator, busy), ComputerUpgradeState::Waiting);
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {busy} {NEW_IMAGE}")),
        0
    );
}

#[tokio::test]
async fn a_golden_still_building_leaves_the_computer_waiting() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .fleet
        .home
        .building_images
        .lock()
        .unwrap()
        .push(NEW_IMAGE.to_owned());
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Waiting);

    operator.fleet.home.building_images.lock().unwrap().clear();
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
}

#[tokio::test]
async fn a_host_holding_other_files_fails_the_upgrade_before_any_computer() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    let mut other = files();
    other[0].bytes = 8;
    *operator.fleet.home.staged.lock().unwrap() = vec![StagedImage::Conflict(other)];
    operator.advance_image_upgrade().await.unwrap();
    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(upgrade_state(&operator), (UpgradeState::Failed, true));
    assert_eq!(operator.fleet.home.logged("replace"), 0);
}

#[tokio::test]
async fn one_upgrade_at_a_time_and_versions_are_immutable() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        operator
            .start_image_upgrade(&request(vec![id], 1))
            .await
            .unwrap(),
        Err(StartUpgradeError::AnotherUnderWay)
    );
    operator.repo.image_upgrades.lock().unwrap()[0].finished = true;
    let mut reused = request(vec![id], 1);
    reused.sources[0].file.bytes = 99;
    assert_eq!(
        operator.start_image_upgrade(&reused).await.unwrap(),
        Err(StartUpgradeError::VersionReused(
            ImageVersion::try_new(NEW_IMAGE).unwrap()
        ))
    );
    let unknown = ComputerId::new_from_uuid(Uuid::from_u128(77));
    assert_eq!(
        operator
            .start_image_upgrade(&request(vec![unknown], 1))
            .await
            .unwrap(),
        Err(StartUpgradeError::UnknownComputer(unknown))
    );
}

#[tokio::test]
async fn a_refusal_before_the_computer_was_touched_fails_it_without_a_rollback() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .fleet
        .home
        .refused_images
        .lock()
        .unwrap()
        .push(NEW_IMAGE.to_owned());
    operator
        .start_image_upgrade(&request(vec![id, running(&operator, 2).await], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;

    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Failed);
    // Nothing to roll back and no reconnect to wait for.
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {BASE_IMAGE}")),
        0
    );
    assert_eq!(operator.fleet.home.logged(&format!("start {id}")), 0);
    let (state, finished) = upgrade_state(&operator);
    assert_eq!((state, finished), (UpgradeState::Paused, true));
}

#[tokio::test]
async fn a_failed_replacement_that_left_the_computer_on_its_own_disk_starts_it_and_fails() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .fleet
        .home
        .put_back_images
        .lock()
        .unwrap()
        .push(NEW_IMAGE.to_owned());
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;

    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Failed);
    assert_eq!(operator.fleet.home.logged(&format!("start {id}")), 1);
    assert!(operator.fleet.home.state_of_disk(id).running);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Paused, true));
}

#[tokio::test]
async fn a_replacement_cut_short_is_asked_again_and_verified_from_the_boot() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    // As if the pass died before it saved Verifying.
    {
        let mut upgrades = operator.repo.image_upgrades.lock().unwrap();
        upgrades[0].computers[0].state = ComputerUpgradeState::Replacing;
    }
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {NEW_IMAGE}")),
        2
    );
}

#[tokio::test]
async fn past_its_deadline_an_upgrade_skips_what_waits_and_leaves_what_is_under_way() {
    let operator = upgrade_operator(vec![]).await;
    let first = running(&operator, 1).await;
    let second = running(&operator, 2).await;
    operator
        .start_image_upgrade(&request(vec![first, second], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    assert_eq!(state_of(&operator, first), ComputerUpgradeState::Verifying);
    operator.repo.image_upgrades.lock().unwrap()[0]
        .upgrade
        .idle_deadline_at = now() - crate::domain::image_upgrade::UPGRADE_GRACE;

    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(
        state_of(&operator, first),
        ComputerUpgradeState::RollbackFailed
    );
    assert_eq!(state_of(&operator, second), ComputerUpgradeState::Skipped);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Paused, true));
}

#[tokio::test]
async fn staging_that_never_finishes_fails_at_the_deadline() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    operator.advance_image_upgrade().await.unwrap();
    operator.repo.image_upgrades.lock().unwrap()[0]
        .upgrade
        .idle_deadline_at = now() - crate::domain::image_upgrade::UPGRADE_GRACE;

    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(upgrade_state(&operator), (UpgradeState::Failed, true));
    assert_eq!(operator.fleet.home.logged("replace"), 0);
}

fn set_row(
    operator: &Operator,
    id: ComputerId,
    change: impl FnOnce(&mut crate::domain::image_upgrade::ComputerUpgrade),
) {
    let mut upgrades = operator.repo.image_upgrades.lock().unwrap();
    let row = upgrades[0]
        .computers
        .iter_mut()
        .find(|row| row.computer_id == id)
        .unwrap();
    change(row);
}

#[tokio::test]
async fn a_replacement_resumed_after_the_boot_counts_macrod_from_when_it_was_asked() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    // The pass that asked died after the host booted the new disk and
    // macrod connected, before it saved Verifying.
    set_row(&operator, id, |row| {
        row.state = ComputerUpgradeState::Replacing;
        row.phase_started_at = Some(now() - Duration::minutes(2));
        row.reconnected_at = Some(now() - Duration::minutes(1));
    });

    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Upgraded);
    assert_eq!(image_of(&operator, id), NEW_IMAGE);
}

#[tokio::test]
async fn a_late_boot_after_a_resumed_replacement_gets_its_whole_reconnect_timeout() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    // Asked long ago; the host boots it only now, and macrod has not come.
    set_row(&operator, id, |row| {
        row.state = ComputerUpgradeState::Replacing;
        row.phase_started_at = Some(now() - Duration::minutes(30));
        row.reconnected_at = None;
    });

    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
    operator.advance_image_upgrade().await.unwrap();
    // Not rolled back: the timeout runs from the host's answer.
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {BASE_IMAGE}")),
        0
    );
}

#[tokio::test]
async fn a_computer_crashing_on_its_old_disk_is_not_restarted_past_the_reconnect_timeout() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    // Rolled back once, long ago; it keeps going down on its old disk.
    operator.fleet.home.system_disks.lock().unwrap().insert(
        id,
        (BASE_IMAGE.to_owned(), Some(NEW_IMAGE.to_owned()), false),
    );
    set_row(&operator, id, |row| {
        row.state = ComputerUpgradeState::RollingBack;
        row.phase_started_at = Some(now() - Duration::minutes(9));
    });

    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(operator.fleet.home.logged(&format!("start {id}")), 1);
    // The repeat kept the first send's time: the timeout still comes.
    set_row(&operator, id, |row| {
        assert_eq!(row.phase_started_at, Some(now() - Duration::minutes(9)));
        row.phase_started_at = Some(now() - Duration::minutes(11));
    });
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        state_of(&operator, id),
        ComputerUpgradeState::RollbackFailed
    );
}

#[tokio::test]
async fn a_fresh_replacement_does_not_count_a_connection_from_before_its_boot() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    set_row(&operator, id, |row| {
        row.reconnected_at = Some(now() - Duration::seconds(1));
    });
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
    // The earlier connection never counts.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Verifying);
}

#[tokio::test]
async fn at_the_deadline_a_computer_that_reconnected_is_upgraded_not_abandoned() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    operator
        .repo
        .apply(id, Event::MacrodConnected, now())
        .await
        .unwrap();
    operator.repo.image_upgrades.lock().unwrap()[0]
        .upgrade
        .idle_deadline_at = now() - crate::domain::image_upgrade::UPGRADE_GRACE;

    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Upgraded);
    assert_eq!(image_of(&operator, id), NEW_IMAGE);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Done, true));
}

#[tokio::test]
async fn a_rollback_cut_short_before_its_host_call_is_sent_again() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    stage_and_roll(&operator).await;
    // Saved RollingBack, then the pass died: the host still runs the new disk.
    set_row(&operator, id, |row| {
        row.state = ComputerUpgradeState::RollingBack;
        row.phase_started_at = Some(now());
    });

    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {BASE_IMAGE}")),
        1
    );
    assert_eq!(
        operator.fleet.home.state_of_disk(id).image.as_str(),
        BASE_IMAGE
    );
    // Once there, it is not sent again.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("replace {id} {BASE_IMAGE}")),
        1
    );
}

#[tokio::test]
async fn a_staging_request_the_host_never_took_is_sent_again() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    *operator.fleet.home.stage_failures.lock().unwrap() = 1;
    // An older failed staging of this image is what the host would report.
    *operator.fleet.home.staged.lock().unwrap() =
        vec![StagedImage::Failed("an earlier attempt".to_owned())];

    assert!(operator.advance_image_upgrade().await.is_err());
    // Asked again, not polled: the old failure never ends the upgrade.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(operator.fleet.home.logged(&format!("stage {NEW_IMAGE}")), 2);
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Staging);
}

#[tokio::test]
async fn staging_counts_a_host_once_the_images_goldens_are_ready() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    staged_everywhere(&operator);
    *operator.fleet.home.goldens.lock().unwrap() = vec![
        GoldenState::Building,
        GoldenState::Building,
        GoldenState::Ready,
    ];

    // The first pass asks for the files; the second sees them and asks for
    // the golden, which is building.
    operator.advance_image_upgrade().await.unwrap();
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("build golden {NEW_IMAGE}")),
        1
    );
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Staging);

    // Later passes read where it stands instead of asking again.
    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(
        operator.fleet.home.logged(&format!("golden {NEW_IMAGE}")),
        1
    );
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Staging);

    operator.advance_image_upgrade().await.unwrap();
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Rolling);
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("build golden {NEW_IMAGE}")),
        1
    );
    assert_eq!(operator.fleet.home.logged("replace"), 0);
}

#[tokio::test]
async fn a_golden_that_fails_to_build_fails_the_upgrade_before_any_computer() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    staged_everywhere(&operator);
    *operator.fleet.home.goldens.lock().unwrap() = vec![
        GoldenState::Building,
        GoldenState::Failed("the guest never settled".to_owned()),
    ];

    for _ in 0..3 {
        operator.advance_image_upgrade().await.unwrap();
    }

    assert_eq!(upgrade_state(&operator), (UpgradeState::Failed, true));
    assert_eq!(
        operator.repo.image_upgrades.lock().unwrap()[0]
            .upgrade
            .error
            .as_deref(),
        Some(
            "the golden of macro-box/2026-11-24a on host 00000000-0000-4000-8000-000000000001 failed to build: the guest never settled"
        )
    );
    assert_eq!(operator.fleet.home.logged("replace"), 0);
}

#[tokio::test]
async fn staging_also_builds_the_golden_of_an_upgraded_computers_own_shape() {
    let operator = upgrade_operator(vec![]).await;
    let id = running(&operator, 1).await;
    // Bought at a larger size before there was one computer.
    operator
        .repo
        .computers
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .resources
        .memory_gib = crate::domain::spec::MemoryGib::new(16);
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    staged_everywhere(&operator);

    operator.advance_image_upgrade().await.unwrap();
    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("build golden {NEW_IMAGE} 4/8")),
        1
    );
    assert_eq!(
        operator
            .fleet
            .home
            .logged(&format!("build golden {NEW_IMAGE} 4/16")),
        1
    );
    assert_eq!(upgrade_state(&operator).0, UpgradeState::Rolling);
}

#[tokio::test]
async fn an_upgrade_whose_computers_are_gone_still_prepares_every_admitting_host() {
    let operator = upgrade_operator(vec![]).await;
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    let id = running(&operator, 1).await;
    operator
        .start_image_upgrade(&request(vec![id], 1))
        .await
        .unwrap()
        .unwrap();
    operator.repo.computers.lock().unwrap().remove(&id);
    *operator.fleet.microvm.staged.lock().unwrap() = vec![StagedImage::Ready(Some(files()))];

    operator.advance_image_upgrade().await.unwrap();
    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(state_of(&operator, id), ComputerUpgradeState::Skipped);
    assert_eq!(
        operator.fleet.microvm.logged(&format!("stage {NEW_IMAGE}")),
        1
    );
    assert_eq!(
        operator
            .fleet
            .microvm
            .logged(&format!("build golden {NEW_IMAGE}")),
        1
    );
    assert_eq!(operator.fleet.home.logged("stage"), 0);
    assert_eq!(upgrade_state(&operator), (UpgradeState::Done, true));
}

#[tokio::test]
async fn an_upgrade_of_no_computers_stages_every_admitting_host_and_finishes() {
    let operator = upgrade_operator(vec![]).await;
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    operator
        .start_image_upgrade(&request(vec![], 1))
        .await
        .unwrap()
        .unwrap();
    *operator.fleet.microvm.staged.lock().unwrap() = vec![StagedImage::Ready(Some(files()))];

    operator.advance_image_upgrade().await.unwrap();
    operator.advance_image_upgrade().await.unwrap();

    assert_eq!(
        operator.fleet.microvm.logged(&format!("stage {NEW_IMAGE}")),
        1
    );
    assert_eq!(
        operator
            .fleet
            .microvm
            .logged(&format!("build golden {NEW_IMAGE}")),
        1
    );
    assert_eq!(upgrade_state(&operator), (UpgradeState::Done, true));
}

#[tokio::test]
async fn the_goldens_pass_builds_what_an_admitting_host_lacks_and_leaves_ready_ones_alone() {
    let operator = upgrade_operator(vec![])
        .await
        .with_new_computer_images(std::sync::Arc::new(GuestImages {
            regular: GuestImage::try_new("macro-box/2026-12-01a").unwrap(),
            agent: GuestImage::try_new("macro-box-agent/2026-12-01a").unwrap(),
        }));
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    // The agent image's golden is ready; the other is absent, then building
    // once asked.
    *operator.fleet.microvm.goldens.lock().unwrap() = vec![
        GoldenState::Ready,
        GoldenState::Absent,
        GoldenState::Building,
    ];

    let pass = operator.ensure_goldens().await.unwrap();

    assert_eq!(
        pass,
        crate::domain::operator::GoldensPass {
            hosts: 1,
            ready: 1,
            started: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        *operator.fleet.microvm.calls.lock().unwrap(),
        vec![
            "golden macro-box-agent/2026-12-01a 4/8".to_owned(),
            "golden macro-box/2026-12-01a 4/8".to_owned(),
            "build golden macro-box/2026-12-01a 4/8".to_owned(),
        ]
    );
    // The home host is a local Docker host: no goldens.
    assert!(operator.fleet.home.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_goldens_pass_leaves_a_failed_build_and_counts_an_image_the_host_lacks() {
    let operator = upgrade_operator(vec![])
        .await
        .with_new_computer_images(std::sync::Arc::new(GuestImages {
            regular: GuestImage::try_new("macro-box/2026-12-01a").unwrap(),
            agent: GuestImage::try_new("macro-box-agent/2026-12-01a").unwrap(),
        }));
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    operator
        .fleet
        .microvm
        .missing_images
        .lock()
        .unwrap()
        .push("macro-box-agent/2026-12-01a".to_owned());
    *operator.fleet.microvm.goldens.lock().unwrap() = vec![
        GoldenState::Absent,
        GoldenState::Failed("the guest never settled".to_owned()),
    ];

    let pass = operator.ensure_goldens().await.unwrap();

    assert_eq!(
        pass,
        crate::domain::operator::GoldensPass {
            hosts: 1,
            failed: 1,
            image_missing: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        operator
            .fleet
            .microvm
            .logged("build golden macro-box/2026-12-01a"),
        0
    );
}

#[tokio::test]
async fn the_goldens_pass_remembers_a_failed_golden_until_it_is_no_longer_failed() {
    let image = GuestImage::try_new("macro-box/2026-12-01a").unwrap();
    let operator = upgrade_operator(vec![])
        .await
        .with_new_computer_images(std::sync::Arc::new(GuestImages {
            regular: image.clone(),
            agent: image.clone(),
        }));
    operator.repo.other_admitting.lock().unwrap().push(MICROVM);
    *operator.fleet.microvm.goldens.lock().unwrap() = vec![
        GoldenState::Failed("the guest never settled".to_owned()),
        GoldenState::Failed("the guest never settled".to_owned()),
        GoldenState::Ready,
    ];
    let failed_golden = (
        MICROVM,
        image,
        crate::domain::spec::COMPUTER_SPEC.resources(),
    );

    // Two passes find it failed: the error is logged on the first only.
    assert_eq!(operator.ensure_goldens().await.unwrap().failed, 1);
    assert_eq!(
        *operator.failed_goldens.lock().unwrap(),
        std::collections::HashSet::from([failed_golden.clone()])
    );
    assert_eq!(operator.ensure_goldens().await.unwrap().failed, 1);
    assert_eq!(
        *operator.failed_goldens.lock().unwrap(),
        std::collections::HashSet::from([failed_golden])
    );

    assert_eq!(operator.ensure_goldens().await.unwrap().ready, 1);
    assert!(operator.failed_goldens.lock().unwrap().is_empty());
}

fn published(image: &str) -> crate::domain::image_admin::ImageRelease {
    crate::domain::image_admin::ImageRelease {
        version: ImageVersion::try_new(image).unwrap(),
        source_sha: crate::domain::image_admin::SourceSha::try_new(&"c".repeat(40)).unwrap(),
        files: crate::domain::image_upgrade::ImageFiles::try_new(files()).unwrap(),
        published_by: crate::domain::image_admin::Actor::try_new("ci").unwrap(),
        published_at: now(),
        staged: true,
    }
}

fn desired(
    family: crate::domain::image_admin::ImageFamily,
    image: &str,
) -> crate::domain::image_admin::DesiredImage {
    crate::domain::image_admin::DesiredImage {
        family,
        version: ImageVersion::try_new(image).unwrap(),
        set_by: crate::domain::image_admin::Actor::try_new("ci").unwrap(),
        set_at: now(),
    }
}

/// A ready golden nothing uses.
fn unused_golden(image: &str) -> HostGolden {
    HostGolden {
        image: GuestImage::try_new(image).unwrap(),
        vcpus: 4,
        memory_mib: 8192,
        state: GoldenState::Ready,
        clones: 0,
        computers: 0,
    }
}

#[test]
fn the_prune_keeps_each_familys_desired_previous_and_newer_images_and_deletes_older_unused_ones() {
    use crate::domain::image_admin::ImageFamily;
    use crate::domain::operator::{GoldenVerdict, KeptImages, KeptReason};

    // Newest first, as the catalog lists them.
    let releases = [
        published("macro-box-agent/2026-12-06a"),
        published("macro-box/2026-12-05a"),
        published("macro-box-agent/2026-12-05a"),
        published("macro-box/2026-12-04a"),
        published("macro-box-agent/2026-12-04a"),
        published("macro-box/2026-12-03a"),
        published("macro-box-agent/2026-12-03a"),
    ];
    let kept = KeptImages::new(
        &[
            desired(ImageFamily::Regular, "macro-box/2026-12-05a"),
            desired(ImageFamily::Agent, "macro-box-agent/2026-12-05a"),
        ],
        &releases,
        true,
        Some(&ImageVersion::try_new("macro-box-agent/2026-12-03a").unwrap()),
    );

    for (image, verdict) in [
        (
            "macro-box/2026-12-05a",
            GoldenVerdict::Keep(KeptReason::Desired),
        ),
        (
            "macro-box-agent/2026-12-05a",
            GoldenVerdict::Keep(KeptReason::Desired),
        ),
        (
            "macro-box/2026-12-04a",
            GoldenVerdict::Keep(KeptReason::Previous),
        ),
        (
            "macro-box-agent/2026-12-04a",
            GoldenVerdict::Keep(KeptReason::Previous),
        ),
        (
            "macro-box-agent/2026-12-06a",
            GoldenVerdict::Keep(KeptReason::Newer),
        ),
        (
            "macro-box-agent/2026-12-03a",
            GoldenVerdict::Keep(KeptReason::Upgrading),
        ),
        ("macro-box/2026-12-03a", GoldenVerdict::Delete),
        // Published before the catalog, or past the releases read.
        ("macro-box/2026-11-20a", GoldenVerdict::Delete),
        ("macro-box-agent/2026-11-20a", GoldenVerdict::Delete),
        // No family's desired image lives in this directory.
        (
            "macro-box-test/1",
            GoldenVerdict::Keep(KeptReason::UnknownFamily),
        ),
    ] {
        assert_eq!(kept.verdict(&unused_golden(image)), verdict, "{image}");
    }
}

#[test]
fn the_prune_keeps_an_old_golden_anything_on_its_host_uses() {
    use crate::domain::image_admin::ImageFamily;
    use crate::domain::operator::{GoldenVerdict, KeptImages, KeptReason};

    let kept = KeptImages::new(
        &[desired(ImageFamily::Regular, "macro-box/2026-12-05a")],
        &[published("macro-box/2026-12-05a")],
        true,
        None,
    );

    assert_eq!(
        kept.verdict(&HostGolden {
            clones: 3,
            ..unused_golden("macro-box/2026-11-20a")
        }),
        GoldenVerdict::Keep(KeptReason::Cloned)
    );
    assert_eq!(
        kept.verdict(&HostGolden {
            computers: 1,
            ..unused_golden("macro-box/2026-11-20a")
        }),
        GoldenVerdict::Keep(KeptReason::Computers)
    );
    assert_eq!(
        kept.verdict(&HostGolden {
            state: GoldenState::Building,
            ..unused_golden("macro-box/2026-11-20a")
        }),
        GoldenVerdict::Keep(KeptReason::Building)
    );
    assert_eq!(
        kept.verdict(&HostGolden {
            state: GoldenState::Failed("the guest never settled".to_owned()),
            ..unused_golden("macro-box/2026-11-20a")
        }),
        GoldenVerdict::Delete
    );
}

#[test]
fn a_family_whose_desired_image_is_unset_or_older_than_the_releases_read_keeps_every_golden() {
    use crate::domain::image_admin::ImageFamily;
    use crate::domain::operator::{GoldenVerdict, KeptImages, KeptReason};

    // The regular family's desired image is not among the releases read;
    // the agent family has none.
    let kept = KeptImages::new(
        &[desired(ImageFamily::Regular, "macro-box/2026-10-01a")],
        &[
            published("macro-box/2026-12-05a"),
            published("macro-box-agent/2026-12-05a"),
        ],
        false,
        None,
    );

    for (image, verdict) in [
        (
            "macro-box/2026-10-01a",
            GoldenVerdict::Keep(KeptReason::Desired),
        ),
        (
            "macro-box/2026-09-01a",
            GoldenVerdict::Keep(KeptReason::UnknownFamily),
        ),
        (
            "macro-box/2026-12-05a",
            GoldenVerdict::Keep(KeptReason::UnknownFamily),
        ),
        (
            "macro-box-agent/2026-11-01a",
            GoldenVerdict::Keep(KeptReason::UnknownFamily),
        ),
    ] {
        assert_eq!(kept.verdict(&unused_golden(image)), verdict, "{image}");
    }
}

#[test]
fn a_family_whose_previous_release_may_be_past_the_releases_read_keeps_every_golden() {
    use crate::domain::image_admin::ImageFamily;
    use crate::domain::operator::{GoldenVerdict, KeptImages, KeptReason};

    let desired = [desired(ImageFamily::Regular, "macro-box/2026-12-05a")];
    let releases = [published("macro-box/2026-12-05a")];

    // Only some releases were read: the previous one may be older.
    let partly_read = KeptImages::new(&desired, &releases, false, None);
    assert_eq!(
        partly_read.verdict(&unused_golden("macro-box/2026-11-20a")),
        GoldenVerdict::Keep(KeptReason::UnknownFamily)
    );

    // Every release was read: the family never had a previous one.
    let all_read = KeptImages::new(&desired, &releases, true, None);
    assert_eq!(
        all_read.verdict(&unused_golden("macro-box/2026-11-20a")),
        GoldenVerdict::Delete
    );
}

#[tokio::test]
async fn the_goldens_prune_deletes_only_the_old_goldens_nothing_uses() {
    use crate::domain::image_admin::ImageFamily;

    let operator = upgrade_operator(vec![]).await;
    let catalog = crate::domain::fakes::FakeImageCatalog::default();
    // Oldest first, as the fake stores them.
    *catalog.releases.lock().unwrap() = vec![
        published("macro-box/2026-12-04a"),
        published("macro-box/2026-12-05a"),
    ];
    *operator.fleet.microvm.host_goldens.lock().unwrap() = vec![
        unused_golden("macro-box/2026-12-05a"),
        unused_golden("macro-box/2026-12-04a"),
        unused_golden("macro-box/2026-11-20a"),
        HostGolden {
            clones: 2,
            ..unused_golden("macro-box/2026-11-21a")
        },
    ];

    // Nothing desired yet: nothing is known, nothing is deleted.
    assert_eq!(
        operator.prune_goldens(&catalog).await.unwrap(),
        crate::domain::operator::GoldensPrune::default()
    );
    assert_eq!(operator.fleet.microvm.logged("delete golden"), 0);

    catalog.desired.lock().unwrap().insert(
        ImageFamily::Regular,
        desired(ImageFamily::Regular, "macro-box/2026-12-05a"),
    );
    let pass = operator.prune_goldens(&catalog).await.unwrap();

    assert_eq!(
        pass,
        crate::domain::operator::GoldensPrune {
            hosts: 1,
            kept: 3,
            deleted: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        *operator.fleet.microvm.calls.lock().unwrap(),
        vec!["delete golden macro-box/2026-11-20a".to_owned()]
    );
    assert_eq!(operator.fleet.microvm.host_goldens.lock().unwrap().len(), 3);
    // The home host is a local Docker host: no goldens.
    assert!(operator.fleet.home.calls.lock().unwrap().is_empty());
}
