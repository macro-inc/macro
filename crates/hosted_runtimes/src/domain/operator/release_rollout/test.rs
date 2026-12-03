//! The rollout pass over in-memory channels, updates and catalog: batches,
//! retries, exclusions, halts that page once, and promotion.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use semver::Version;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;
use uuid::Uuid;

use super::*;
use crate::domain::fakes::{
    FakeReleaseCatalog, FakeReleaseChannels, FakeRepo, MovingClock, StoredRuntimeUpdate, now,
};
use crate::domain::ids::ComputerId;
use crate::domain::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, MaxUnavailableMs, NewReleaseChannel, PauseReason,
    RuntimeMajor,
};
use crate::domain::release_rollout::RolloutBatch;
use crate::domain::runtime_release::{RuntimeCatalogError, release_key};
use crate::domain::runtime_update::RuntimeUpdateOutcome;

const OLD_SHA: &str = "1111111111111111111111111111111111111111";
const NEW_SHA: &str = "2222222222222222222222222222222222222222";
const DIGEST: &str = "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c";

/// Presigns nothing: a URL of the shape S3 presigns.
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

type Rollout = ReleaseRollout<
    FakeReleaseChannels,
    FakeRepo,
    FakeReleaseCatalog,
    FakeBundleUrls,
    Arc<MovingClock>,
>;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn computer(n: u128) -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(n))
}

fn stable() -> ChannelName {
    ChannelName::try_new("stable").unwrap()
}

/// A release record as the release workflow writes it.
fn publish(catalog: &FakeReleaseCatalog, text: &str, sha: &str) {
    let release = version(text);
    catalog.put(
        &release_key(&release),
        serde_json::json!({
            "version": text,
            "sourceSha": sha,
            "digest": DIGEST,
            "muppetApi": 5,
            "major": release.major,
            "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime.drv",
        })
        .to_string(),
    );
}

/// The default channel `stable` of major 1 with `settings`, and `computers`
/// ready agent computers on it, numbered from 1.
async fn rollout(settings: ChannelSettings, computers: u128) -> (Rollout, Arc<MovingClock>) {
    let channels = FakeReleaseChannels::default();
    channels
        .create(
            NewReleaseChannel {
                name: stable(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    is_default: true,
                    ..settings
                },
            },
            now(),
        )
        .await
        .unwrap();
    for n in 1..=computers {
        channels.add_computer(computer(n));
        channels
            .computers
            .lock()
            .unwrap()
            .get_mut(&computer(n))
            .unwrap()
            .ready = true;
    }
    let catalog = FakeReleaseCatalog::default();
    publish(&catalog, "1.0.0", OLD_SHA);
    publish(&catalog, "1.1.0", NEW_SHA);
    let clock = MovingClock::new();
    let rollout = ReleaseRollout::new(
        channels,
        FakeRepo::default(),
        catalog,
        FakeBundleUrls,
        Arc::clone(&clock),
    );
    (rollout, clock)
}

/// Make `version` the channel's candidate, as the CLI's promotion does.
async fn promote(rollout: &Rollout, text: &str) {
    rollout
        .channels
        .set_candidate(&stable(), &version(text), now())
        .await
        .unwrap();
}

fn updates(rollout: &Rollout) -> Vec<StoredRuntimeUpdate> {
    rollout.updates.runtime_updates.lock().unwrap().clone()
}

/// End every running update of `computers` with `outcome` at `at`, and as
/// storage does, record what an applied one installed with it.
fn finish(
    rollout: &Rollout,
    computers: &[ComputerId],
    outcome: RuntimeUpdateOutcome,
    at: DateTime<Utc>,
) {
    for update in rollout.updates.runtime_updates.lock().unwrap().iter_mut() {
        if update.outcome.is_none() && computers.contains(&update.computer) {
            update.outcome = Some(outcome);
            update.finished_at = Some(at);
            if outcome == RuntimeUpdateOutcome::Applied {
                rollout
                    .channels
                    .computers
                    .lock()
                    .unwrap()
                    .entry(update.computer)
                    .or_default()
                    .version = update
                    .rollout
                    .as_ref()
                    .map(|rollout| rollout.version.clone());
            }
        }
    }
}

fn running(rollout: &Rollout) -> Vec<ComputerId> {
    updates(rollout)
        .iter()
        .filter(|update| update.outcome.is_none())
        .map(|update| update.computer)
        .collect()
}

fn channel(rollout: &Rollout) -> ReleaseChannel {
    rollout.channels.channels.lock().unwrap()[&stable()].clone()
}

/// The pages the operator's alert keys on, by message.
#[derive(Clone, Default)]
struct Pages(Arc<std::sync::Mutex<Vec<String>>>);

impl Pages {
    /// Capture this thread's pages until the guard drops.
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        // With a single live dispatcher, tracing caches a callsite's
        // interest from whichever thread meets it first, which may be
        // another test's with no subscriber. A dispatcher that lives for
        // the whole run keeps every callsite's interest from all of them.
        static SHARED: std::sync::OnceLock<tracing::Dispatch> = std::sync::OnceLock::new();
        SHARED.get_or_init(|| tracing::Dispatch::new(tracing_subscriber::registry()));
        let pages = Self::default();
        let guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(pages.clone()));
        (pages, guard)
    }

    fn messages(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

/// Reads an event's message.
struct Message(String);

impl tracing::field::Visit for Message {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl<S: tracing::Subscriber> Layer<S> for Pages {
    fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
        let halted = event
            .metadata()
            .fields()
            .iter()
            .any(|field| field.name() == "rollout.halted");
        if halted && *event.metadata().level() == tracing::Level::ERROR {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.0.lock().unwrap().push(message.0);
        }
    }
}

/// Whether `computer` can start an update now.
fn set_ready(rollout: &Rollout, computer: ComputerId, ready: bool) {
    rollout
        .channels
        .computers
        .lock()
        .unwrap()
        .get_mut(&computer)
        .unwrap()
        .ready = ready;
}

#[tokio::test]
async fn with_no_channel_rows_nothing_rolls() {
    let (rollout, _) = rollout(ChannelSettings::default(), 3).await;
    rollout.channels.channels.lock().unwrap().clear();

    rollout.pass().await.unwrap();

    assert!(updates(&rollout).is_empty());
}

#[tokio::test]
async fn a_paused_channel_starts_nothing() {
    let (rollout, _) = rollout(ChannelSettings::default(), 3).await;
    promote(&rollout, "1.1.0").await;
    rollout
        .channels
        .pause(
            &stable(),
            &PauseReason::try_new("held by an operator").unwrap(),
            now(),
        )
        .await
        .unwrap();

    let (pages, _default) = Pages::capture();

    rollout.pass().await.unwrap();
    rollout.pass().await.unwrap();

    assert!(updates(&rollout).is_empty());
    assert_eq!(channel(&rollout).candidate, Some(version("1.1.0")));
    // An operator's pause pages once too, as a pause rather than a halt.
    assert_eq!(pages.messages(), vec!["release channel paused".to_owned()]);
}

#[tokio::test]
async fn following_the_newest_release_makes_it_the_candidate() {
    let (rollout, _) = rollout(
        ChannelSettings {
            follow_newest: true,
            ..ChannelSettings::default()
        },
        0,
    )
    .await;
    // A prerelease and another major are not followed.
    publish(&rollout.catalog, "1.2.0-rc.1", NEW_SHA);
    publish(&rollout.catalog, "2.0.0", NEW_SHA);

    rollout.pass().await.unwrap();

    // With no computers, the candidate is promoted on the same pass.
    let promoted = channel(&rollout);
    assert_eq!(promoted.target, Some(version("1.1.0")));
    assert_eq!(promoted.candidate, None);

    // An older newest release never replaces a newer target.
    rollout
        .channels
        .set_candidate(&stable(), &version("1.2.0-rc.1"), now())
        .await
        .unwrap();
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.2.0-rc.1")));
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.2.0-rc.1")));
    assert_eq!(channel(&rollout).candidate, None);
}

#[tokio::test]
async fn a_pass_that_read_the_channel_before_an_operator_rollback_never_undoes_it() {
    let (rollout, _) = rollout(
        ChannelSettings {
            follow_newest: true,
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    // A pass reads the channel, then waits on the catalog and its plan.
    let read = channel(&rollout);

    // Meanwhile the operator pauses it, stops it following its newest
    // release and makes an older one its candidate, to roll back.
    let reason = PauseReason::try_new("rolling back").unwrap();
    assert!(
        rollout
            .channels
            .pause(&stable(), &reason, now())
            .await
            .unwrap()
    );
    rollout
        .channels
        .update_settings(
            &stable(),
            &ChannelSettings {
                follow_newest: false,
                ..read.settings.clone()
            },
            now(),
        )
        .await
        .unwrap();
    promote(&rollout, "1.0.0").await;
    let rolled_back = channel(&rollout);

    // The pass's writes, from its read, change nothing: no newest release
    // replaces the rollback, nothing is promoted and no pause is replaced.
    assert_eq!(rollout.follow_newest(read.clone()).await.unwrap(), None);
    assert!(
        !rollout
            .channels
            .promote_candidate(&read, &version("1.1.0"), now())
            .await
            .unwrap()
    );
    rollout
        .halt(&read, "a stale judgement".to_owned())
        .await
        .unwrap();
    let after = channel(&rollout);
    assert_eq!(after.candidate, rolled_back.candidate);
    assert_eq!(after.target, rolled_back.target);
    assert_eq!(after.updated_at, rolled_back.updated_at);
    assert_eq!(
        after.pause.map(|pause| pause.reason),
        Some(reason),
        "the operator's pause and reason stand (paged, as a found pause is)"
    );

    // Unpaused, the next pass reads the channel again and rolls the
    // rollback before it follows anything newer.
    assert!(rollout.channels.unpause(&stable(), now()).await.unwrap());
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.0.0")));
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(
        updates(&rollout)[0].bundle.version,
        OLD_SHA,
        "the rollback (1.0.0) is what rolls out"
    );
}

#[tokio::test]
async fn batches_start_only_after_the_previous_one_applied() {
    let (rollout, _) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![10, 50, 100]).unwrap(),
            ..ChannelSettings::default()
        },
        10,
    )
    .await;
    promote(&rollout, "1.1.0").await;

    // 10 computers in 10/50/100 percent batches: 1, then 4, then 5.
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
    let first = &updates(&rollout)[0];
    assert_eq!(first.bundle.version, NEW_SHA);
    assert_eq!(first.bundle.digest, DIGEST);
    assert_eq!(
        first.rollout,
        Some(RolloutBatch {
            channel: stable(),
            version: version("1.1.0"),
            batch: 1,
        })
    );

    // Nothing more starts while the first batch runs.
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 1);

    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(
        rollout.channels.computers.lock().unwrap()[&computer(1)].version,
        Some(version("1.1.0"))
    );
    assert_eq!(
        running(&rollout),
        vec![computer(2), computer(3), computer(4), computer(5)]
    );
    assert!(
        updates(&rollout)[1..]
            .iter()
            .all(|update| update.rollout.as_ref().unwrap().batch == 2)
    );

    // One computer of the second batch still running holds the third.
    finish(
        &rollout,
        &[computer(2), computer(3), computer(4)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(5)]);

    finish(
        &rollout,
        &[computer(5)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    // The last batch has 5, but at most 4 updates of a channel wait or
    // run at once; the fifth starts as soon as one finishes.
    rollout.pass().await.unwrap();
    assert_eq!(
        running(&rollout),
        vec![computer(6), computer(7), computer(8), computer(9)]
    );
    finish(
        &rollout,
        &[computer(6)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(
        running(&rollout),
        vec![computer(7), computer(8), computer(9), computer(10)]
    );
    assert_eq!(channel(&rollout).candidate, Some(version("1.1.0")));

    // Once every computer runs it, the candidate becomes the target.
    let rest: Vec<ComputerId> = (7..=10).map(computer).collect();
    finish(&rollout, &rest, RuntimeUpdateOutcome::Applied, now());
    rollout.pass().await.unwrap();
    let promoted = channel(&rollout);
    assert_eq!(promoted.target, Some(version("1.1.0")));
    assert_eq!(promoted.candidate, None);
    assert_eq!(updates(&rollout).len(), 10);

    // A computer that joins later gets the target on the next pass.
    rollout.channels.add_computer(computer(11));
    rollout
        .channels
        .computers
        .lock()
        .unwrap()
        .get_mut(&computer(11))
        .unwrap()
        .ready = true;
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(11)]);
}

#[tokio::test]
async fn a_busy_computer_is_retried_after_a_doubling_backoff() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    finish(&rollout, &[computer(1)], RuntimeUpdateOutcome::Busy, now());

    // Five minutes after the first refusal.
    clock.advance(Duration::minutes(5) - Duration::seconds(1));
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 1);
    clock.advance(Duration::seconds(1));
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(updates(&rollout)[1].rollout.as_ref().unwrap().batch, 1);

    // Ten minutes after the second.
    let second = now() + Duration::minutes(5);
    finish(&rollout, &[computer(1)], RuntimeUpdateOutcome::Busy, second);
    clock.advance(Duration::minutes(10) - Duration::seconds(1));
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 2);
    clock.advance(Duration::seconds(1));
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 3);
    assert_eq!(channel(&rollout).pause, None);
}

#[tokio::test]
async fn an_incompatible_computer_is_skipped_and_the_rest_promote() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 2).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Incompatible,
        now(),
    );
    finish(
        &rollout,
        &[computer(2)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    clock.advance(Duration::hours(2));
    rollout.pass().await.unwrap();

    assert_eq!(updates(&rollout).len(), 2);
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));
    let computers = rollout.channels.computers.lock().unwrap();
    assert_eq!(computers[&computer(1)].version, None);
    assert_eq!(computers[&computer(2)].version, Some(version("1.1.0")));
}

#[tokio::test]
async fn a_rollback_pauses_the_channel_and_pages_once() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 3).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout).len(), 3);
    finish(
        &rollout,
        &[computer(2)],
        RuntimeUpdateOutcome::RolledBack,
        now(),
    );
    finish(
        &rollout,
        &[computer(1), computer(3)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    let (pages, _default) = Pages::capture();
    for _ in 0..5 {
        clock.advance(Duration::hours(2));
        rollout.pass().await.unwrap();
    }

    assert_eq!(pages.messages().len(), 1);
    let paused = channel(&rollout);
    let pause = paused.pause.unwrap();
    assert_eq!(
        pause.reason.as_str(),
        format!("{} rolled back 1.1.0 in batch 1", computer(2))
    );
    assert_eq!(pause.notified_at, Some(now() + Duration::hours(2)));
    assert_eq!(paused.candidate, Some(version("1.1.0")));
    assert_eq!(updates(&rollout).len(), 3);

    // Resuming retries the computer; the rollback it paused for does not
    // pause the channel again.
    rollout
        .channels
        .unpause(&stable(), clock.now())
        .await
        .unwrap();
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).pause, None);
    assert_eq!(running(&rollout), vec![computer(2)]);
    assert_eq!(pages.messages().len(), 1);
}

#[tokio::test]
async fn a_batch_over_the_downtime_limit_halts_the_next() {
    let (rollout, _) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![50, 100]).unwrap(),
            max_unavailable: Some(MaxUnavailableMs::try_new(30_000).unwrap()),
            ..ChannelSettings::default()
        },
        4,
    )
    .await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1), computer(2)]);
    {
        let mut stored = rollout.updates.runtime_updates.lock().unwrap();
        stored[0].fenced_at = Some(now());
        stored[0].back_online_at = Some(now() + Duration::seconds(20));
        stored[1].fenced_at = Some(now());
        stored[1].back_online_at = Some(now() + Duration::seconds(45));
    }
    finish(
        &rollout,
        &[computer(1), computer(2)],
        RuntimeUpdateOutcome::Applied,
        now() + Duration::seconds(50),
    );

    rollout.pass().await.unwrap();

    assert_eq!(updates(&rollout).len(), 2);
    assert_eq!(
        channel(&rollout).pause.unwrap().reason.as_str(),
        "p95 unavailable 45000 ms > 30000 ms in batch 1"
    );
}

#[tokio::test]
async fn a_batch_judged_within_the_limit_is_marked_judged() {
    let (rollout, _) = rollout(
        ChannelSettings {
            max_unavailable: Some(MaxUnavailableMs::try_new(30_000).unwrap()),
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    rollout.updates.runtime_updates.lock().unwrap()[0].fenced_at = Some(now());
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    // Awaiting its online report: not judged yet.
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout)[0].downtime_judged_at, None);

    rollout.updates.runtime_updates.lock().unwrap()[0].back_online_at =
        Some(now() + Duration::seconds(10));
    rollout.pass().await.unwrap();
    assert!(updates(&rollout)[0].downtime_judged_at.is_some());
}

#[tokio::test]
async fn a_computer_whose_image_changed_gets_the_release_again() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));
    assert!(running(&rollout).is_empty());

    // A new image boots its own runtime: storage forgets the release.
    rollout
        .channels
        .computers
        .lock()
        .unwrap()
        .get_mut(&computer(1))
        .unwrap()
        .version = None;

    // Its applied update is history; the target rolls to it again.
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(updates(&rollout).len(), 2);
}

#[tokio::test]
async fn a_candidate_missing_from_the_catalog_pauses_the_channel() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    // A candidate the catalog has not published, as a promotion without a
    // check could leave.
    promote(&rollout, "1.3.0").await;

    rollout.pass().await.unwrap();

    assert!(updates(&rollout).is_empty());
    let pause = channel(&rollout).pause.unwrap();
    assert_eq!(pause.reason.as_str(), "1.3.0 is not in the release catalog");
    assert!(pause.notified_at.is_some());
}

#[tokio::test]
async fn a_sleeping_computer_blocks_neither_batches_nor_promotion() {
    let (rollout, _) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![50, 100]).unwrap(),
            ..ChannelSettings::default()
        },
        4,
    )
    .await;
    promote(&rollout, "1.1.0").await;
    // Stopped before the rollout began, and never started.
    set_ready(&rollout, computer(2), false);

    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1), computer(3)]);
    finish(
        &rollout,
        &[computer(1), computer(3)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(4)]);
    finish(
        &rollout,
        &[computer(4)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    // Every running computer has it: the sleeper does not hold promotion.
    rollout.pass().await.unwrap();
    let promoted = channel(&rollout);
    assert_eq!(promoted.target, Some(version("1.1.0")));
    assert!(running(&rollout).is_empty());

    // Once it runs, the next pass rolls the target to it.
    set_ready(&rollout, computer(2), true);
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(2)]);
}

#[tokio::test]
async fn a_computer_that_slept_before_its_claim_is_deferred_then_backed_off() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 2).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    // The control plane refused the first because it had hibernated, so
    // the guest never ran the update.
    for update in rollout.updates.runtime_updates.lock().unwrap().iter_mut() {
        update.deferred = update.computer == computer(1);
    }
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Refused,
        now(),
    );
    finish(
        &rollout,
        &[computer(2)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    set_ready(&rollout, computer(1), false);

    // Asleep, it holds no promotion.
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));

    // Awake again, it waits out the busy backoff, then starts.
    set_ready(&rollout, computer(1), true);
    rollout.pass().await.unwrap();
    assert!(running(&rollout).is_empty());
    clock.advance(Duration::minutes(5));
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
}

#[tokio::test]
async fn a_control_plane_refusal_of_a_running_computer_backs_off() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    // Not marked deferred: the computer ran, so it was a try.
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Refused,
        now(),
    );

    rollout.pass().await.unwrap();
    assert!(running(&rollout).is_empty());
    clock.advance(Duration::minutes(5));
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
}

#[tokio::test]
async fn a_held_computer_pauses_the_channel_and_pages_once() {
    let (rollout, _) = rollout(ChannelSettings::default(), 2).await;
    promote(&rollout, "1.1.0").await;
    rollout
        .channels
        .computers
        .lock()
        .unwrap()
        .get_mut(&computer(2))
        .unwrap()
        .held_since = Some(now());
    let (pages, _default) = Pages::capture();

    rollout.pass().await.unwrap();
    rollout.pass().await.unwrap();

    assert!(updates(&rollout).is_empty());
    assert_eq!(
        channel(&rollout).pause.unwrap().reason.as_str(),
        format!("{} is held for operator recovery during 1.1.0", computer(2))
    );
    assert_eq!(
        pages.messages(),
        vec!["release channel rollout halted".to_owned()]
    );
}

#[tokio::test]
async fn a_computer_whose_guest_refuses_three_times_is_skipped() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    for refusal in 1..=3 {
        rollout.pass().await.unwrap();
        assert_eq!(updates(&rollout).len(), refusal);
        finish(
            &rollout,
            &[computer(1)],
            RuntimeUpdateOutcome::Refused,
            clock.now(),
        );
        clock.advance(Duration::hours(1));
    }

    rollout.pass().await.unwrap();

    assert_eq!(updates(&rollout).len(), 3);
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));
}

#[tokio::test]
async fn an_agent_that_never_reports_back_counts_as_down_for_the_window() {
    let (rollout, clock) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![50, 100]).unwrap(),
            max_unavailable: Some(MaxUnavailableMs::try_new(60_000).unwrap()),
            ..ChannelSettings::default()
        },
        2,
    )
    .await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    rollout.updates.runtime_updates.lock().unwrap()[0].fenced_at = Some(now());
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    // While it may still report back, the next batch waits.
    clock.advance(Duration::minutes(29));
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 1);
    assert_eq!(channel(&rollout).pause, None);

    clock.advance(Duration::minutes(1));
    rollout.pass().await.unwrap();
    assert_eq!(updates(&rollout).len(), 1);
    assert_eq!(
        channel(&rollout).pause.unwrap().reason.as_str(),
        "p95 unavailable 1800000 ms > 60000 ms in batch 1"
    );
}

#[tokio::test]
async fn a_channel_whose_pass_another_replica_runs_is_skipped() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    let elsewhere = rollout
        .channels
        .lock_rollout(&stable())
        .await
        .unwrap()
        .unwrap();

    rollout.pass().await.unwrap();
    assert!(updates(&rollout).is_empty());

    drop(elsewhere);
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
}

#[tokio::test]
async fn a_release_that_applied_after_a_rollback_is_rolled_back_on_its_computer() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    // A (1.0.0) rolls out and becomes the target.
    promote(&rollout, "1.0.0").await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.0.0")));

    // B (1.1.0) starts; the operator pauses the channel and rolls it back
    // to A; then B applies.
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
    let reason = PauseReason::try_new("rolling back").unwrap();
    rollout
        .channels
        .pause(&stable(), &reason, now())
        .await
        .unwrap();
    promote(&rollout, "1.0.0").await;
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    assert_eq!(
        rollout.channels.computers.lock().unwrap()[&computer(1)].version,
        Some(version("1.1.0")),
        "what the computer runs is recorded with B's outcome"
    );

    // Resumed, the computer runs B, not A: A rolls to it again.
    rollout.channels.unpause(&stable(), now()).await.unwrap();
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(updates(&rollout).last().unwrap().bundle.version, OLD_SHA);
}

#[tokio::test]
async fn a_followed_candidate_is_replaced_only_once_its_updates_finished() {
    let (rollout, _) = rollout(
        ChannelSettings {
            follow_newest: true,
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.1.0")));
    assert_eq!(running(&rollout), vec![computer(1)]);

    publish(&rollout.catalog, "1.2.0", OLD_SHA);
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.1.0")));

    // Its applied update is recorded as the replaced candidate goes.
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.2.0")));
    assert_eq!(
        rollout.channels.computers.lock().unwrap()[&computer(1)].version,
        Some(version("1.1.0"))
    );
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(updates(&rollout)[1].bundle.version, OLD_SHA);
}

#[tokio::test]
async fn after_a_resume_a_held_computer_is_skipped_until_a_new_hold() {
    let (rollout, clock) = rollout(ChannelSettings::default(), 2).await;
    promote(&rollout, "1.1.0").await;
    let hold = |since| {
        rollout
            .channels
            .computers
            .lock()
            .unwrap()
            .get_mut(&computer(2))
            .unwrap()
            .held_since = Some(since);
    };
    hold(now());
    rollout.pass().await.unwrap();
    assert!(channel(&rollout).pause.is_some());

    // The operator resumes without fixing it: the channel rolls on without
    // the held computer, and promotes.
    clock.advance(Duration::minutes(10));
    rollout
        .channels
        .unpause(&stable(), clock.now())
        .await
        .unwrap();
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).pause, None);
    assert_eq!(running(&rollout), vec![computer(1)]);
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        clock.now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));

    // A new hold after the resume pauses it again.
    clock.advance(Duration::minutes(1));
    hold(clock.now());
    rollout.pass().await.unwrap();
    assert!(channel(&rollout).pause.is_some());
}

#[tokio::test]
async fn the_channel_span_names_the_releases_the_pass_acts_on() {
    use opentelemetry::trace::TracerProvider;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};

    let (rollout, _) = rollout(
        ChannelSettings {
            follow_newest: true,
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    {
        let _default = tracing::subscriber::set_default(subscriber);
        rollout.pass().await.unwrap();
    }

    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let channel_span = spans
        .iter()
        .find(|span| span.name == "computer.release_rollout.channel")
        .unwrap();
    let field = |key: &str| {
        channel_span
            .attributes
            .iter()
            .find(|attribute| attribute.key.as_str() == key)
            .map(|attribute| attribute.value.to_string())
    };
    // Recorded after following the newest release, not as the pass read it.
    assert_eq!(field("candidate").as_deref(), Some("1.1.0"));
    assert_eq!(field("started").as_deref(), Some("1"));
    assert_eq!(field("halted"), None);
}

#[tokio::test]
async fn a_batch_larger_than_the_in_flight_cap_fills_before_the_next_starts() {
    let (rollout, _) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![50, 100]).unwrap(),
            ..ChannelSettings::default()
        },
        10,
    )
    .await;
    promote(&rollout, "1.1.0").await;

    // The first batch has 5; at most 4 run at once.
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), (1..=4).map(computer).collect::<Vec<_>>());
    let first: Vec<ComputerId> = (1..=4).map(computer).collect();
    finish(&rollout, &first, RuntimeUpdateOutcome::Applied, now());

    // The fifth still belongs to the first batch: the second waits for it.
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(5)]);
    assert_eq!(
        updates(&rollout)
            .last()
            .unwrap()
            .rollout
            .as_ref()
            .unwrap()
            .batch,
        1
    );
}

#[tokio::test]
async fn a_late_update_of_an_earlier_batch_is_judged_for_downtime() {
    let (rollout, clock) = rollout(
        ChannelSettings {
            batches: BatchPlan::try_new(vec![50, 100]).unwrap(),
            max_unavailable: Some(MaxUnavailableMs::try_new(30_000).unwrap()),
            ..ChannelSettings::default()
        },
        4,
    )
    .await;
    promote(&rollout, "1.1.0").await;
    let stamp = |computer_id: ComputerId, down: i64| {
        for update in rollout.updates.runtime_updates.lock().unwrap().iter_mut() {
            if update.computer == computer_id && update.outcome.is_none() {
                update.fenced_at = Some(clock.now());
                update.back_online_at = Some(clock.now() + Duration::seconds(down));
            }
        }
    };

    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(1), computer(2)]);
    // The second slept before its claim: deferred, it holds no batch.
    for update in rollout.updates.runtime_updates.lock().unwrap().iter_mut() {
        update.deferred = update.computer == computer(2);
    }
    finish(
        &rollout,
        &[computer(2)],
        RuntimeUpdateOutcome::Refused,
        clock.now(),
    );
    set_ready(&rollout, computer(2), false);
    stamp(computer(1), 20);
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        clock.now() + Duration::seconds(30),
    );
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(3), computer(4)]);

    // It wakes and is retried in its own batch while the second runs.
    set_ready(&rollout, computer(2), true);
    clock.advance(Duration::minutes(5));
    rollout.pass().await.unwrap();
    assert_eq!(
        running(&rollout),
        vec![computer(3), computer(4), computer(2)]
    );
    stamp(computer(2), 45);
    stamp(computer(3), 20);
    stamp(computer(4), 20);
    let all: Vec<ComputerId> = (2..=4).map(computer).collect();
    finish(
        &rollout,
        &all,
        RuntimeUpdateOutcome::Applied,
        clock.now() + Duration::seconds(50),
    );

    rollout.pass().await.unwrap();

    assert_eq!(channel(&rollout).target, None);
    assert_eq!(
        channel(&rollout).pause.unwrap().reason.as_str(),
        "p95 unavailable 45000 ms > 30000 ms in batch 1"
    );
}

#[tokio::test]
async fn an_update_superseded_by_another_release_is_not_recorded_again() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));

    // On another channel it applies 1.2.0, then comes back.
    let beta = ChannelName::try_new("beta").unwrap();
    {
        let mut later = updates(&rollout)[0].clone();
        later.id = Uuid::now_v7();
        later.rollout = Some(RolloutBatch {
            channel: beta,
            version: version("1.2.0"),
            batch: 1,
        });
        rollout.updates.runtime_updates.lock().unwrap().push(later);
    }
    rollout
        .channels
        .computers
        .lock()
        .unwrap()
        .get_mut(&computer(1))
        .unwrap()
        .version = Some(version("1.2.0"));

    rollout.pass().await.unwrap();

    // It runs 1.2.0, so the channel rolls its 1.1.0 to it again.
    assert_eq!(
        rollout.channels.computers.lock().unwrap()[&computer(1)].version,
        Some(version("1.2.0"))
    );
    assert_eq!(running(&rollout), vec![computer(1)]);
    assert_eq!(updates(&rollout).last().unwrap().bundle.version, NEW_SHA);
}

#[tokio::test]
async fn a_new_candidate_waits_for_the_targets_updates() {
    let (rollout, _) = rollout(
        ChannelSettings {
            follow_newest: true,
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).target, Some(version("1.1.0")));

    // A computer joins and gets the target.
    rollout.channels.add_computer(computer(2));
    set_ready(&rollout, computer(2), true);
    rollout.pass().await.unwrap();
    assert_eq!(running(&rollout), vec![computer(2)]);

    // A newer release waits until the target's update finished.
    publish(&rollout.catalog, "1.2.0", OLD_SHA);
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, None);
    assert_eq!(running(&rollout), vec![computer(2)]);

    finish(
        &rollout,
        &[computer(2)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.2.0")));
    assert_eq!(
        rollout.channels.computers.lock().unwrap()[&computer(2)].version,
        Some(version("1.1.0"))
    );
}

#[tokio::test]
async fn a_followed_candidate_is_replaced_only_once_its_downtime_is_judged() {
    let (rollout, clock) = rollout(
        ChannelSettings {
            follow_newest: true,
            max_unavailable: Some(MaxUnavailableMs::try_new(60_000).unwrap()),
            ..ChannelSettings::default()
        },
        1,
    )
    .await;
    rollout.pass().await.unwrap();
    rollout.updates.runtime_updates.lock().unwrap()[0].fenced_at = Some(now());
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::Applied,
        now(),
    );

    // Applied, but its agent has not reported back yet.
    publish(&rollout.catalog, "1.2.0", OLD_SHA);
    clock.advance(Duration::minutes(1));
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.1.0")));

    rollout.updates.runtime_updates.lock().unwrap()[0].back_online_at =
        Some(now() + Duration::seconds(10));
    rollout.pass().await.unwrap();
    assert_eq!(channel(&rollout).candidate, Some(version("1.2.0")));
}

#[tokio::test]
async fn the_fake_like_postgres_starts_nothing_on_a_held_computer() {
    let (rollout, _) = rollout(ChannelSettings::default(), 1).await;
    promote(&rollout, "1.1.0").await;
    rollout.pass().await.unwrap();
    finish(
        &rollout,
        &[computer(1)],
        RuntimeUpdateOutcome::NeedsOperator,
        now(),
    );
    let bundle = updates(&rollout)[0].bundle.clone();

    assert_eq!(
        rollout
            .updates
            .request_runtime_update(computer(1), &bundle)
            .await
            .unwrap(),
        None
    );

    rollout.updates.runtime_updates.lock().unwrap()[0].cleared = true;
    assert!(
        rollout
            .updates
            .request_runtime_update(computer(1), &bundle)
            .await
            .unwrap()
            .is_some()
    );
}
