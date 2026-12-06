//! The guest's runtime transaction, in the daemon: [`RustTransaction`].
//! The image carries no runtime: `runtime.install` selects a computer's
//! first (and again after an image change resets it), and an update
//! replaces it:
//!
//! - download only from the enrollment's runtime bucket, check the digest,
//!   extract into a staged bundle;
//! - check the brain's behavior can run on it (exit 6, `Incompatible`);
//! - fence the agent and wait for its drain receipt (`Busy` if it doesn't
//!   drain, nothing changed);
//! - switch the selection atomically under the restart lock and the land
//!   lock, restart the agent and wait for its readiness receipt;
//! - roll back to the previous runtime on failure (`RolledBack`, or
//!   `RollbackFailed` if that doesn't come up ready).
//!
//! A journal records an owned transaction, so one interrupted (the daemon
//! killed or the guest crashed) is reconciled by [`RustTransaction::recover`]
//! before the daemon serves (its unit's `ExecStartPre`, which the agent's
//! unit is ordered after).
//!
//! Everything the agent can write (its checkout, receipts and restart
//! marker) is read as the agent in a sandboxed transient unit
//! ([`AgentView`]): root never opens the agent's paths or runs git with the
//! agent's configuration.

mod agent;
mod archive;
mod bundles;
mod system;
#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use teammate_guest_protocol::command::RuntimeOutcome;
use teammate_guest_protocol::runtime::{
    BundleOrigin, GuestRuntimeOutcome, RuntimeBundle, RuntimePhase, RuntimeRefusal,
    RuntimeUpdateProgress,
};
use tokio::sync::mpsc::UnboundedSender;
use tracing::Instrument as _;
use url::Url;

use super::runtime::{RuntimeTransaction, phase_span};
pub(crate) use agent::{
    AgentService, AgentView, BundleDownload, Commit, DownloadError, Invocation, Reference,
};
use agent::{DrainReceipt, ReadyReceipt, compatible_package, parse_head, trimmed};
use bundles::{Bundles, Journal, JournalPhase, Selection};
pub(crate) use system::TransactionConfig;

/// The transaction's paths, as `_agent.nix` gives them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Paths {
    /// The staged bundles, the selection, the journal and the lock.
    pub bundles: PathBuf,
    /// The fence, the replayed schedules, the agent's receipts and the
    /// inspection's git metadata.
    pub control: PathBuf,
    /// The lock agent restarts take.
    pub restart_lock: PathBuf,
    /// The bundle origin this computer's enrollment named.
    pub bundle_origin: PathBuf,
    /// The running system, whose change resets the selection.
    pub image_system: PathBuf,
    /// The agent service's cgroup.
    pub agent_cgroup: PathBuf,
    /// The agent's checkout.
    pub workspace: PathBuf,
    /// The revision of the agent's last healthy boot.
    pub last_good: PathBuf,
    /// The revision the running agent booted.
    pub boot_head: PathBuf,
}

/// How long the transaction waits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TransactionTiming {
    /// For the agent's drain receipt after the fence goes up.
    pub drain: Duration,
    /// For the agent's readiness receipt after a restart.
    pub ready: Duration,
    /// Between looks at a receipt, which the agent only writes.
    pub poll: Duration,
}

impl TransactionTiming {
    /// Within the agent unit's own start and stop timeouts.
    pub const DEFAULT: Self = Self {
        drain: Duration::from_secs(45),
        ready: Duration::from_secs(195),
        poll: Duration::from_millis(200),
    };
}

/// The transaction over its boundaries.
pub(crate) struct RustTransaction<Service, View, Download> {
    service: Service,
    view: View,
    download: Download,
    paths: Paths,
    bundles: Bundles,
    timing: TransactionTiming,
    /// The daemon's own view of processes, which tells one hidden from the
    /// agent's view from one that exited.
    proc: PathBuf,
}

/// Why a transaction ended without applying, which decides the result it
/// reports.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    Refused(RuntimeRefusal),
    /// Fixed text.
    Busy(&'static str),
    /// Fixed text and a revision: never a path or anything else the agent
    /// wrote.
    Incompatible(String),
}

impl Stop {
    fn result(&self) -> GuestRuntimeOutcome {
        match self {
            Self::Refused(reason) => GuestRuntimeOutcome::Refused { reason: *reason },
            Self::Busy(_) => GuestRuntimeOutcome::Busy {},
            Self::Incompatible(_) => GuestRuntimeOutcome::Incompatible {},
        }
    }

    /// The span's `reason`: a refusal's string form, or the text.
    fn reason(&self) -> &str {
        match self {
            Self::Refused(reason) => reason.into(),
            Self::Busy(reason) => reason,
            Self::Incompatible(reason) => reason,
        }
    }
}

/// A stop before the journal was written (nothing to undo) or after.
#[derive(Debug)]
enum Failure {
    Unowned(Stop),
    Owned(Stop),
}

/// How a reconciliation fell short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unreconciled {
    /// The previous runtime could not be selected and restarted: the
    /// journal stays for the next try.
    Kept,
    /// It was selected and restarted, but did not become ready.
    NotReady,
}

/// Whether a reconciliation restarts the agent (`Recover`, the agent is
/// running) or only restores the selection the agent starts on (`Boot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Boot,
    Recover,
}

/// Where a recovery runs: the daemon unit's `ExecStartPre`, or the daemon
/// once its unit has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    BeforeStart,
    Serving,
}

/// The locks an owned transaction holds until it and its rollback end.
struct Held<LandLock> {
    restart: Option<File>,
    land: Option<LandLock>,
}

impl<Service: AgentService, View: AgentView, Download: BundleDownload>
    RustTransaction<Service, View, Download>
{
    pub fn new(
        service: Service,
        view: View,
        download: Download,
        paths: Paths,
        timing: TransactionTiming,
    ) -> Self {
        Self {
            service,
            view,
            download,
            bundles: Bundles::new(paths.bundles.clone(), paths.control.clone()),
            paths,
            timing,
            proc: PathBuf::from("/proc"),
        }
    }

    /// Reconcile what an interrupted transaction left, once the daemon
    /// serves (`guest serve`, before it dials): the agent is restarted on
    /// the restored runtime. At boot [`Self::recover_before_start`] has
    /// done it already, so this finds nothing.
    pub async fn recover(&self) {
        self.recover_at(Stage::Serving).await;
    }

    /// The daemon unit's `ExecStartPre` (`guest recover-runtime`): at boot,
    /// before the agent's first start, the selection a changed image
    /// retired goes and a journaled transaction's selection is restored for
    /// that start. Any later time (the daemon restarted) it leaves the
    /// journal to [`Self::recover`]: restarting the agent here would wait
    /// on the daemon's own start, which the agent's unit is ordered after,
    /// until the restart's limit.
    pub async fn recover_before_start(&self) {
        self.recover_at(Stage::BeforeStart).await;
    }

    /// Another transaction holding the lock is left alone.
    async fn recover_at(&self, stage: Stage) {
        let span = tracing::info_span!(
            "teammates.guest.runtime.recover",
            mode = tracing::field::Empty,
            image_changed = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        async {
            let span = tracing::Span::current();
            let _lock = match self.bundles.lock() {
                Ok(Some(lock)) => lock,
                Ok(None) => {
                    span.record("outcome", "another runtime transaction is running");
                    return;
                }
                Err(error) => {
                    tracing::error!(error = %error, "the runtime lock could not be taken");
                    span.record("outcome", "the runtime lock could not be taken");
                    return;
                }
            };
            self.bundles.remove_stages();

            // Boot is the first recovery since the guest booted, before the
            // agent's first start: it only restores the selection the agent
            // then starts on. Any later one (the daemon restarted, the agent
            // running, crash-looping or failed) restarts the agent.
            let first = self
                .bundles
                .first_recovery_since_boot()
                .inspect_err(|error| tracing::error!(error = %error, "the boot marker could not be written"))
                .unwrap_or(false);
            let mode = if first && !self.service.running().await {
                Mode::Boot
            } else {
                Mode::Recover
            };
            span.record("mode", tracing::field::debug(mode));
            if mode == Mode::Recover && stage == Stage::BeforeStart {
                span.record("outcome", "left for the daemon once it serves");
                return;
            }

            if mode == Mode::Boot {
                match self.bundles.initialize_image(&self.paths.image_system) {
                    Ok(changed) => {
                        span.record("image_changed", changed);
                    }
                    Err(error) => {
                        tracing::error!(error = %error, "the image the selection was made on could not be recorded");
                    }
                }
            }
            if let Err(error) = self.bundles.prepare_inspection(&self.paths.workspace) {
                tracing::error!(error = %error, "the inspection's git metadata could not be made");
            }

            match self.reconcile(mode).await {
                Ok(()) => {
                    span.record("outcome", "reconciled");
                }
                Err(unreconciled) => {
                    span.record("outcome", tracing::field::debug(unreconciled));
                    // Release the dispatcher even though the journal stays:
                    // the next transaction reconciles it first.
                    self.bundles.remove_fence();
                }
            }
            if mode == Mode::Boot {
                self.prune().await;
            }
        }
        .instrument(span)
        .await;
    }

    /// Remove the retired bundles no process of the agent runs from, under
    /// the transaction lock the caller holds. The daemon lists the agent's
    /// processes; the agent's view reads which bundles they run from. A
    /// process it can't read keeps every bundle this time.
    async fn prune(&self) {
        let span = tracing::info_span!(
            "teammates.guest.runtime.prune",
            processes = tracing::field::Empty,
            unreadable = tracing::field::Empty,
            removed = tracing::field::Empty,
            in_use = tracing::field::Empty,
            failed = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        async {
            let span = tracing::Span::current();
            let mut pids = Vec::new();
            if let Err(error) = bundles::cgroup_processes(&self.paths.agent_cgroup, &mut pids) {
                tracing::warn!(error = %error, "the agent's processes could not be listed");
                span.record("outcome", "the agent's processes could not be listed");
                return;
            }
            span.record("processes", pids.len());

            let mut in_use = HashSet::new();
            if !pids.is_empty() {
                let Some(scan) = self.view.scan_processes(&self.paths.bundles, &pids).await else {
                    span.record("outcome", "the agent's processes could not be scanned");
                    return;
                };
                // A process the agent doesn't see but the daemon does is
                // hidden from it (`ProtectProc`), not exited.
                let hidden = scan
                    .missing
                    .iter()
                    .filter(|pid| self.proc.join(pid.to_string()).exists())
                    .count();
                let unreadable = scan.unreadable.len() + hidden;
                span.record("unreadable", unreadable);
                if unreadable > 0 {
                    span.record("outcome", "a process of the agent's could not be read");
                    return;
                }
                in_use = scan.bundles;
            }

            let bundles = self.bundles.clone();
            match tokio::task::spawn_blocking(move || bundles.prune(&in_use)).await {
                Ok(Ok(pruned)) => {
                    span.record("removed", pruned.removed);
                    span.record("in_use", pruned.in_use);
                    span.record("failed", pruned.failed);
                    span.record("outcome", "pruned");
                }
                Ok(Err(error)) => {
                    tracing::warn!(error = %error, "the retired bundles were not pruned");
                    span.record("outcome", "the selection or the journal could not be read");
                }
                Err(error) => {
                    tracing::warn!(error = %error, "the prune did not finish");
                    span.record("outcome", "the prune did not finish");
                }
            }
        }
        .instrument(span)
        .await;
    }

    /// Undo the journaled transaction, if any.
    async fn reconcile(&self, mode: Mode) -> Result<(), Unreconciled> {
        let journal = match self.bundles.journal() {
            Ok(Some(journal)) => journal,
            Ok(None) => {
                self.bundles.remove_fence();
                return Ok(());
            }
            Err(error) => {
                tracing::error!(error = %error, "the runtime journal is unreadable");
                return Err(Unreconciled::Kept);
            }
        };

        if mode == Mode::Boot {
            // A process fenced before a guest crash can have a pending
            // schedule on disk even once this boot restores the runtime.
            self.bundles
                .write_replay_schedules(&journal.token)
                .inspect_err(|error| tracing::error!(error = %error, "the schedule replay could not be written"))
                .map_err(|_| Unreconciled::Kept)?;
        }

        // Fenced but not yet switched, or switched back already: the agent
        // still runs the previous runtime.
        let not_switched = journal.phase == JournalPhase::Draining
            || (self.bundles.selection().ok().as_ref() == Some(&journal.previous)
                && self
                    .service
                    .invocation()
                    .await
                    .is_some_and(|invocation| invocation.as_str() == journal.invocation));
        if not_switched {
            tracing::info!("aborting the update before its restart");
            return self.clear().map_err(|()| Unreconciled::Kept);
        }

        let restored = self.bundles.select(&journal.previous).is_ok()
            && self.bundles.selection().ok().as_ref() == Some(&journal.previous);
        if !restored {
            return Err(Unreconciled::Kept);
        }
        tracing::info!(previous = %journal.previous, "restored the previous runtime");
        if mode == Mode::Boot {
            // The agent starts on the restored selection.
            return self.clear().map_err(|()| Unreconciled::Kept);
        }

        if !self.service.restart().await {
            return Err(Unreconciled::Kept);
        }
        let identity = self.bundles.identity(&journal.previous);
        let ready = match &identity {
            Ok(identity) => {
                self.wait_for(self.timing.ready, || {
                    self.baseline_ready(identity, &journal.head, &journal.token)
                })
                .await
            }
            Err(error) => {
                tracing::error!(error = %error, "the previous runtime has no identity");
                false
            }
        };
        // Either way the outcome is committed and queued work released.
        let cleared = self.clear();
        match (ready, cleared) {
            (true, Ok(())) => Ok(()),
            (true, Err(())) => Err(Unreconciled::Kept),
            (false, _) => Err(Unreconciled::NotReady),
        }
    }

    /// Commit the outcome (no journal), then release queued work (no fence).
    fn clear(&self) -> Result<(), ()> {
        self.bundles
            .clear()
            .inspect_err(
                |error| tracing::error!(error = %error, "the runtime journal could not be cleared"),
            )
            .map_err(|_| ())
    }

    async fn wait_for<Check, Checked>(&self, limit: Duration, mut check: Check) -> bool
    where
        Check: FnMut() -> Checked,
        Checked: Future<Output = bool>,
    {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            if check().await {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(self.timing.poll).await;
        }
    }

    /// The running invocation's readiness receipt names `runtime` and
    /// `head`, and while fenced, it drained for `token`.
    async fn baseline_ready(&self, runtime: &str, head: &str, token: &str) -> bool {
        let Some(invocation) = self.service.invocation().await else {
            return false;
        };
        if !self.ready_receipt(&invocation, runtime, head).await {
            return false;
        }
        !self.bundles.fence_exists() || self.drained(&invocation, token).await
    }

    async fn ready_receipt(&self, invocation: &Invocation, runtime: &str, head: &str) -> bool {
        let Some(text) = self.view.read(&self.bundles.ready_receipt()).await else {
            return false;
        };
        serde_json::from_str::<ReadyReceipt>(&text).is_ok_and(|receipt| {
            receipt.invocation == invocation.as_str()
                && receipt.runtime == runtime
                && receipt.head == head
        })
    }

    /// `invocation` is still the running one, and its receipt is ready.
    async fn baseline_receipt(
        &self,
        invocation: &Invocation,
        runtime: &str,
        head: &Commit,
    ) -> bool {
        self.service.invocation().await.as_ref() == Some(invocation)
            && self.ready_receipt(invocation, runtime, head.as_str()).await
    }

    async fn drained(&self, invocation: &Invocation, token: &str) -> bool {
        let Some(text) = self.view.read(&self.bundles.drain_receipt()).await else {
            return false;
        };
        serde_json::from_str::<DrainReceipt>(&text).is_ok_and(|receipt| {
            receipt.invocation == invocation.as_str() && receipt.token == token
        })
    }

    /// The commit the agent's `HEAD` names.
    async fn head_revision(&self) -> Option<Commit> {
        let head = self
            .view
            .read(&self.paths.workspace.join(".git/HEAD"))
            .await?;
        let reference = parse_head(trimmed(&head))?;
        self.view.resolve(&reference).await
    }

    /// Whether `revision` (as the agent wrote it) can run on the runtime at
    /// `runtime`.
    async fn compatible(&self, revision: &str, runtimes: &[&Path]) -> bool {
        let Some(revision) = Commit::parse(revision) else {
            return false;
        };
        let Some(behavior) = self.view.package_json(&revision).await else {
            return false;
        };
        let Ok(behavior) = serde_json::from_slice::<serde_json::Value>(&behavior) else {
            return false;
        };
        runtimes.iter().all(|runtime| {
            let read = |path: &str| -> Option<serde_json::Value> {
                serde_json::from_slice(&std::fs::read(runtime.join(path)).ok()?).ok()
            };
            match (
                read("template.json"),
                read("node_modules/@macro-inc/muppet/package.json"),
            ) {
                (Some(template), Some(muppet)) => compatible_package(&behavior, &template, &muppet),
                _ => false,
            }
        })
    }

    /// Both the live revision and the last good one run on every runtime in
    /// `runtimes`: the agent may boot either after the switch.
    async fn verify_live_and_last_good(
        &self,
        head: &Commit,
        runtimes: &[&Path],
    ) -> Result<(), Stop> {
        let Some(good) = self.view.read(&self.paths.last_good).await else {
            return Err(Stop::Refused(RuntimeRefusal::LastGoodRevisionUnreadable));
        };
        self.verify_revisions(&[head.as_str(), trimmed(&good)], runtimes)
            .await
    }

    /// Every revision (as the agent wrote it) runs on every runtime.
    async fn verify_revisions(&self, revisions: &[&str], runtimes: &[&Path]) -> Result<(), Stop> {
        for revision in revisions {
            if !self.compatible(revision, runtimes).await {
                let named =
                    Commit::parse(revision).map_or("that is not a commit id", |_| *revision);
                return Err(Stop::Incompatible(format!(
                    "behavior revision {named} is incompatible"
                )));
            }
        }
        Ok(())
    }

    /// The bundle's version, if it is a download of it from this computer's
    /// bundle origin exactly.
    fn checked_version(&self, bundle: &RuntimeBundle) -> Result<Commit, Stop> {
        let origin = std::fs::read_to_string(&self.paths.bundle_origin)
            .ok()
            .and_then(|text| Url::parse(text.trim()).ok())
            .and_then(|url| BundleOrigin::new(url).ok())
            .ok_or(Stop::Refused(RuntimeRefusal::NoBundleOrigin))?;
        if !bundle.valid(&origin) {
            return Err(Stop::Refused(RuntimeRefusal::NotFromBundleOrigin));
        }
        Commit::parse(&bundle.version).ok_or(Stop::Refused(RuntimeRefusal::MalformedRequest))
    }

    /// Stage `bundle` as `version`'s bundle, unless it already is.
    async fn stage(
        &self,
        bundle: &RuntimeBundle,
        version: &Commit,
        identity: &str,
    ) -> Result<(), Stop> {
        if self.bundles.staged(version) {
            return match self.bundles.identity(&Selection::Bundle(version.clone())) {
                Ok(staged) if staged == identity => Ok(()),
                _ => Err(Stop::Refused(RuntimeRefusal::StagedWithAnotherDigest)),
            };
        }

        let stage = self
            .bundles
            .stage()
            .inspect_err(|error| tracing::error!(error = %error, "the bundle could not be staged"))
            .map_err(|_| Stop::Refused(RuntimeRefusal::StageUnavailable))?;
        let archive = stage.path().join("archive");

        let span = phase_span(RuntimePhase::Download);
        let downloaded = self
            .download
            .download(&bundle.url, &archive)
            .instrument(span.clone())
            .await
            .inspect_err(
                |error| tracing::warn!(parent: &span, error = %error, "the bundle download failed"),
            );
        span.record("completed", downloaded.is_ok());
        downloaded.map_err(|_| Stop::Refused(RuntimeRefusal::DownloadFailed))?;

        let span = phase_span(RuntimePhase::Digest);
        let digest = bundle.digest.clone();
        let checked = archive.clone();
        let matched =
            tokio::task::spawn_blocking(move || archive::digest_matches(&checked, &digest))
                .instrument(span.clone())
                .await
                .is_ok_and(|matched| matched.is_ok_and(|matched| matched));
        span.record("completed", matched);
        if !matched {
            return Err(Stop::Refused(RuntimeRefusal::DigestMismatch));
        }

        let span = phase_span(RuntimePhase::Extract);
        let runtime = stage.path().join("runtime");
        let unpacked = runtime.clone();
        let stamped = format!("{identity}\n");
        let cache_span = tracing::info_span!(
            parent: &span,
            "teammates.guest.runtime.drop_cache",
            files = tracing::field::Empty,
        );
        let extracted = tokio::task::spawn_blocking(move || {
            archive::extract(&archive, &unpacked)?;
            // Unlinked, the archive's pages (downloaded, digested and read
            // again) leave the page cache with it.
            std::fs::remove_file(&archive)?;
            std::fs::write(unpacked.join("identity"), stamped)?;
            archive::seal_contents(&unpacked)?;
            let _entered = cache_span.enter();
            let files = archive::drop_from_cache(&unpacked)?;
            cache_span.record("files", files);
            Ok::<_, archive::ArchiveError>(())
        })
        .instrument(span.clone())
        .await;
        let extracted = match extracted {
            Ok(Ok(())) => self
                .bundles
                .install_stage(&runtime, version)
                .map_err(|error| {
                    tracing::error!(parent: &span, error = %error, "the bundle could not be installed");
                    Stop::Refused(RuntimeRefusal::BundleNotInstalled)
                }),
            Ok(Err(error)) => {
                tracing::warn!(parent: &span, error = %error, "the bundle could not be extracted");
                Err(Stop::Refused(error.refusal()))
            }
            Err(_) => Err(Stop::Refused(RuntimeRefusal::ExtractFailed)),
        };
        span.record("completed", extracted.is_ok());
        extracted
    }

    /// The update after its request and origin were checked, from
    /// `previous`. Locks it takes stay in `held` for a rollback.
    async fn replace(
        &self,
        bundle: &RuntimeBundle,
        version: &Commit,
        previous: &Selection,
        progress: &UnboundedSender<RuntimeUpdateProgress>,
        held: &mut Held<View::LandLock>,
    ) -> Result<(), Failure> {
        use Failure::{Owned, Unowned};

        let previous_identity = self
            .bundles
            .identity(previous)
            .map_err(|_| Unowned(Stop::Refused(RuntimeRefusal::SelectedRuntimeUnidentified)))?;
        let invocation = self
            .service
            .invocation()
            .await
            .ok_or(Unowned(Stop::Refused(RuntimeRefusal::AgentInactive)))?;
        let head = self.head_revision().await.ok_or(Unowned(Stop::Refused(
            RuntimeRefusal::LiveRevisionUnresolved,
        )))?;
        let boot_revision = self
            .view
            .read(&self.paths.boot_head)
            .await
            .ok_or(Unowned(Stop::Refused(RuntimeRefusal::BootRevisionInvalid)))?;
        let boot_revision = match Commit::parse(trimmed(&boot_revision)) {
            Some(boot) if self.view.behavior_matches(&boot, &head).await => boot,
            _ => {
                return Err(Unowned(Stop::Refused(
                    RuntimeRefusal::LiveBehaviorDiffersFromHead,
                )));
            }
        };
        if !self
            .baseline_receipt(&invocation, &previous_identity, &boot_revision)
            .await
        {
            return Err(Unowned(Stop::Refused(RuntimeRefusal::NoReadinessReceipt)));
        }

        let identity = format!("{}:{}", version.as_str(), bundle.digest);
        self.stage(bundle, version, &identity)
            .await
            .map_err(Unowned)?;
        let candidate = self.paths.bundles.join(version.as_str());
        let runtimes = [candidate.as_path()];
        self.verify_live_and_last_good(&head, &runtimes)
            .await
            .map_err(Unowned)?;
        if *previous == Selection::Bundle(version.clone()) {
            tracing::info!("the requested runtime is already selected");
            return Ok(());
        }

        // A land already running can finish and ask for a restart during the
        // drain: the restart lock is taken only at the switch.
        let restart_before = self.view.restart_marker().await;
        let token = uuid::Uuid::now_v7().to_string();
        let mut journal = Journal {
            previous: previous.clone(),
            head: head.as_str().to_owned(),
            invocation: invocation.as_str().to_owned(),
            token: token.clone(),
            phase: JournalPhase::Draining,
        };
        self.bundles
            .record(&journal)
            .map_err(|_| Unowned(Stop::Refused(RuntimeRefusal::JournalNotWritten)))?;
        // From here every stop goes through the journal.
        self.bundles
            .raise_fence(&token)
            .map_err(|_| Owned(Stop::Refused(RuntimeRefusal::FenceNotRaised)))?;

        let span = phase_span(RuntimePhase::DrainWait);
        let _ = progress.send(RuntimeUpdateProgress::Fenced {});
        let drained = self
            .wait_for(self.timing.drain, || self.drained(&invocation, &token))
            .instrument(span.clone())
            .await;
        span.record("completed", drained);
        if !drained {
            return Err(Owned(Stop::Busy("active work did not drain")));
        }

        let span = phase_span(RuntimePhase::Switch);
        let switched = self
            .switch(SwitchFrom {
                version,
                previous_identity: &previous_identity,
                invocation: &invocation,
                boot_revision: &boot_revision,
                restart_before: &restart_before,
                runtimes: &runtimes,
                journal: &mut journal,
                held,
            })
            .instrument(span.clone())
            .await;
        span.record("completed", switched.is_ok());
        switched.map_err(Owned)?;

        let span = phase_span(RuntimePhase::RestartReady);
        tracing::info!(parent: &span, identity = %identity, "restarting the agent on the new runtime");
        let _ = progress.send(RuntimeUpdateProgress::Restarted {});
        let ready = async {
            self.service.restart().await
                && self
                    .wait_for(self.timing.ready, || {
                        self.baseline_ready(&identity, &journal.head, &token)
                    })
                    .await
        }
        .instrument(span.clone())
        .await;
        span.record("completed", ready);
        if !ready {
            return Err(Owned(Stop::Refused(RuntimeRefusal::CandidateNotReady)));
        }
        tracing::info!(identity = %identity, "the new runtime is ready");
        self.bundles
            .clear()
            .map_err(|_| Owned(Stop::Refused(RuntimeRefusal::JournalNotCleared)))
    }

    /// The switch, once drained: under the restart and land locks, nothing
    /// changed while draining, then the selection moves.
    async fn switch(&self, from: SwitchFrom<'_, View::LandLock>) -> Result<(), Stop> {
        let restart = self
            .bundles
            .lock_restarts(&self.paths.restart_lock)
            .ok()
            .flatten()
            .ok_or(Stop::Busy("agent restart is in progress"))?;
        from.held.restart = Some(restart);
        let land = self
            .view
            .lock_land()
            .await
            .ok_or(Stop::Busy("a land or commit is in progress"))?;
        from.held.land = Some(land);

        let head = self
            .head_revision()
            .await
            .ok_or(Stop::Refused(RuntimeRefusal::LiveRevisionUnresolved))?;
        if !self.view.behavior_matches(from.boot_revision, &head).await {
            return Err(Stop::Refused(RuntimeRefusal::BehaviorChangedWhileDraining));
        }
        if self.view.restart_marker().await != *from.restart_before {
            return Err(Stop::Busy("agent restart requested while draining"));
        }
        if !self
            .baseline_receipt(from.invocation, from.previous_identity, from.boot_revision)
            .await
        {
            return Err(Stop::Refused(RuntimeRefusal::BaselineChangedWhileDraining));
        }
        self.verify_live_and_last_good(&head, from.runtimes).await?;

        from.journal.head = head.as_str().to_owned();
        from.journal.phase = JournalPhase::Swapping;
        self.bundles
            .record(from.journal)
            .map_err(|_| Stop::Refused(RuntimeRefusal::JournalNotWritten))?;
        self.bundles
            .select(&Selection::Bundle(from.version.clone()))
            .map_err(|_| Stop::Refused(RuntimeRefusal::NotSelected))
    }

    /// End an owned transaction that stopped: a drain or switch that never
    /// swapped only releases the fence; one that swapped rolls back.
    async fn abort(&self, stop: Stop) -> GuestRuntimeOutcome {
        tracing::Span::current().record("reason", stop.reason());
        let swapped = matches!(
            self.bundles.journal(),
            Ok(Some(Journal {
                phase: JournalPhase::Swapping,
                ..
            }))
        );
        if !swapped {
            if self.reconcile(Mode::Recover).await.is_err() {
                self.bundles.remove_fence();
            }
            return stop.result();
        }

        let span = phase_span(RuntimePhase::Rollback);
        let rolled_back = self.reconcile(Mode::Recover).instrument(span.clone()).await;
        span.record("completed", rolled_back.is_ok());
        match rolled_back {
            Ok(()) => GuestRuntimeOutcome::RolledBack {},
            Err(Unreconciled::Kept) => {
                // Release the dispatcher even though the journal stays.
                self.bundles.remove_fence();
                GuestRuntimeOutcome::RollbackFailed {}
            }
            Err(Unreconciled::NotReady) => GuestRuntimeOutcome::RollbackFailed {},
        }
    }

    /// The lock every transaction takes, or the outcome for not getting it.
    async fn lock(&self) -> Result<File, RuntimeOutcome> {
        let span = tracing::Span::current();
        let lock = match self.bundles.lock() {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                span.record("reason", "another runtime transaction is running");
                return Err(RuntimeOutcome::Busy {});
            }
            Err(error) => {
                tracing::error!(error = %error, "the runtime lock could not be taken");
                let stop = Stop::Refused(RuntimeRefusal::LockUnavailable);
                span.record("reason", stop.reason());
                return Err(finished(stop.result(), None));
            }
        };
        self.bundles.remove_stages();
        // A transaction whose recovery fell short holds the computer until
        // it is reconciled: try again now, and run nothing else this time.
        if !matches!(self.bundles.journal(), Ok(None)) {
            span.record("reason", "an interrupted runtime transaction was pending");
            if self.reconcile(Mode::Recover).await.is_err() {
                self.bundles.remove_fence();
            }
            return Err(RuntimeOutcome::Busy {});
        }
        // A bundle kept for a process that has since exited goes now.
        self.prune().await;
        Ok(lock)
    }
}

/// What the switch checks against, and where it records.
struct SwitchFrom<'a, LandLock> {
    version: &'a Commit,
    previous_identity: &'a str,
    invocation: &'a Invocation,
    boot_revision: &'a Commit,
    restart_before: &'a Option<String>,
    runtimes: &'a [&'a Path],
    journal: &'a mut Journal,
    held: &'a mut Held<LandLock>,
}

fn finished(result: GuestRuntimeOutcome, from: Option<&Selection>) -> RuntimeOutcome {
    RuntimeOutcome::Finished {
        result,
        from: from.map(Selection::to_string),
    }
}

impl<Service: AgentService, View: AgentView, Download: BundleDownload> RuntimeTransaction
    for RustTransaction<Service, View, Download>
{
    fn selected(&self) -> Option<String> {
        match self.bundles.selection() {
            Ok(Selection::Bundle(version)) => Some(version.as_str().to_owned()),
            Ok(Selection::None) => None,
            Err(_) => {
                tracing::warn!("the runtime selection names no bundle version");
                None
            }
        }
    }

    async fn update(
        &self,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
    ) -> RuntimeOutcome {
        let span = tracing::Span::current();
        let _lock = match self.lock().await {
            Ok(lock) => lock,
            Err(outcome) => return outcome,
        };
        let stop = |stop: Stop| {
            span.record("reason", stop.reason());
            finished(stop.result(), None)
        };
        let version = match self.checked_version(bundle) {
            Ok(version) => version,
            Err(reason) => return stop(reason),
        };
        let previous = match self.bundles.selection() {
            Ok(Selection::None) => return stop(Stop::Refused(RuntimeRefusal::NotInstalled)),
            Ok(previous) => previous,
            Err(_) => return stop(Stop::Refused(RuntimeRefusal::UnreadableSelection)),
        };
        span.record("from_version", previous.to_string());
        let _ = progress.send(RuntimeUpdateProgress::Replacing {
            from: previous.to_string(),
        });

        let mut held = Held {
            restart: None,
            land: None,
        };
        let result = match self
            .replace(bundle, &version, &previous, &progress, &mut held)
            .await
        {
            Ok(()) => GuestRuntimeOutcome::Applied {},
            Err(Failure::Unowned(stop)) => {
                span.record("reason", stop.reason());
                stop.result()
            }
            Err(Failure::Owned(stop)) => self.abort(stop).await,
        };
        drop(held);
        // The bundle an applied update retired (or a rolled back candidate)
        // goes now, unless an earlier runtime's process still runs from it.
        self.prune().await;
        finished(result, Some(&previous))
    }

    async fn install(&self, bundle: &RuntimeBundle) -> RuntimeOutcome {
        let span = tracing::Span::current();
        let _lock = match self.lock().await {
            Ok(lock) => lock,
            Err(outcome) => return outcome,
        };
        let stop = |stop: Stop| {
            span.record("reason", stop.reason());
            finished(stop.result(), None)
        };
        let version = match self.checked_version(bundle) {
            Ok(version) => version,
            Err(reason) => return stop(reason),
        };
        // Asked again for the runtime it installed (a lost outcome looks
        // like one never sent): done, even once the agent runs on it.
        let identity = format!("{}:{}", version.as_str(), bundle.digest);
        let selection = self.bundles.selection();
        if let Ok(Selection::Bundle(selected)) = &selection
            && *selected == version
        {
            return match self.bundles.identity(&Selection::Bundle(selected.clone())) {
                Ok(staged) if staged == identity => finished(GuestRuntimeOutcome::Applied {}, None),
                _ => stop(Stop::Refused(RuntimeRefusal::StagedWithAnotherDigest)),
            };
        }
        // A running agent's runtime is replaced by an update, which drains it.
        if self.service.running().await {
            return stop(Stop::Refused(RuntimeRefusal::AgentRunning));
        }
        if !matches!(selection, Ok(Selection::None)) {
            return stop(Stop::Refused(RuntimeRefusal::AlreadyInstalled));
        }

        if let Err(reason) = self.stage(bundle, &version, &identity).await {
            return stop(reason);
        }
        // A brain that survived on the data disk must run on it; a computer
        // with no checkout yet has nothing to check.
        if let Some(head) = self.head_revision().await {
            let good = self.view.read(&self.paths.last_good).await;
            let mut revisions = vec![head.as_str()];
            revisions.extend(good.as_deref().map(trimmed));
            let candidate = self.paths.bundles.join(version.as_str());
            if let Err(reason) = self
                .verify_revisions(&revisions, &[candidate.as_path()])
                .await
            {
                return stop(reason);
            }
        }
        if self.bundles.select(&Selection::Bundle(version)).is_err() {
            return stop(Stop::Refused(RuntimeRefusal::NotSelected));
        }
        // The agent's unit waits for a selection: start it now. Without its
        // environment yet, its other condition keeps it down until
        // `agent.deliver` writes one. A failed start leaves the selection
        // for systemd's next start.
        if !self.service.restart().await {
            tracing::warn!("the agent did not start on its first runtime");
        }
        finished(GuestRuntimeOutcome::Applied {}, None)
    }
}
