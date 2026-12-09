//! The transaction against fakes of its boundaries (the agent's service,
//! its sandboxed view and the bucket) over a real temporary file system.

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use sha2::Digest as _;
use teammate_guest_protocol::command::RuntimeOutcome;
use teammate_guest_protocol::runtime::{
    GuestRuntimeOutcome, RuntimeBundle, RuntimeRefusal, RuntimeUpdateProgress,
};
use tokio::sync::mpsc;

use super::agent::ProcessScan;
use super::archive::{self, ArchiveError};
use super::bundles::{Journal, JournalPhase, Selection};
use super::{
    AgentService, AgentView, BundleDownload, Commit, DownloadError, Invocation, Paths, Reference,
    RustTransaction, TransactionTiming, compatible_package, parse_head,
};
use crate::guest::runtime::RuntimeTransaction as _;

const ORIGIN: &str = "https://bucket.s3.us-east-1.amazonaws.com";
const VERSION: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_VERSION: &str = "fedcba9876543210fedcba9876543210fedcba98";
/// The runtime a computer runs before the cases update it.
const BASE: &str = "3333333333333333333333333333333333333333";
const HEAD: &str = "1111111111111111111111111111111111111111";
const GOOD: &str = "2222222222222222222222222222222222222222";
const TEMPLATE: &str = r#"{"name":"agent","muppetApi":4,"dependencies":{"x":"1.0.0"}}"#;
const BEHAVIOR: &str = r#"{"name":"brain","muppetApi":4,"dependencies":{"x":"1.0.0"}}"#;
const MUPPET: &str = r#"{"apiLevel":4}"#;
const OLD_MUPPET: &str = r#"{"apiLevel":3}"#;

fn commit(id: &str) -> Commit {
    Commit::parse(id).unwrap()
}

/// What happens once the agent has drained, before the switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WhileDraining {
    Nothing,
    BehaviorChanges,
    RestartRequested,
    LandStarts,
}

/// The agent as muppet's maintenance bridge behaves: each start writes a
/// readiness receipt for the runtime selected then (unless that runtime
/// is `unready`), and while fenced it drains if it `drains`.
struct Agent {
    paths: Paths,
    invocations: u32,
    active: bool,
    restarts: u32,
    restart_fails: bool,
    unready: HashSet<String>,
    drains: bool,
    while_draining: WhileDraining,
    drained_once: bool,
    files: HashMap<PathBuf, String>,
    branches: HashMap<String, Commit>,
    packages: HashMap<Commit, String>,
    behavior_matches: bool,
    restart_marker: Option<String>,
    land_held: bool,
    downloads: u32,
    bundle: Option<Vec<u8>>,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<Agent>>);

impl Fake {
    fn agent(&self) -> MutexGuard<'_, Agent> {
        self.0.lock().unwrap()
    }
}

impl Agent {
    fn invocation(&self) -> String {
        format!("{:032x}", self.invocations)
    }

    fn selected_identity(&self) -> String {
        match std::fs::read_link(self.paths.bundles.join("current")) {
            Ok(version) => {
                std::fs::read_to_string(self.paths.bundles.join(version).join("identity"))
                    .unwrap()
                    .trim()
                    .to_owned()
            }
            Err(_) => "none".to_owned(),
        }
    }

    /// A new invocation starts and, when its runtime comes up, is ready.
    fn start(&mut self) {
        self.invocations += 1;
        self.active = true;
        let runtime = self.selected_identity();
        let ready = self.paths.control.join("receipts/ready");
        if self.unready.contains(&runtime) {
            return;
        }
        let head = self.files[&self.paths.boot_head].trim().to_owned();
        let receipt = serde_json::json!({
            "invocation": self.invocation(),
            "runtime": runtime,
            "head": head,
        });
        self.files.insert(ready, receipt.to_string());
    }
}

impl AgentService for Fake {
    async fn invocation(&self) -> Option<Invocation> {
        let agent = self.agent();
        agent
            .active
            .then(|| Invocation::parse(&agent.invocation()).unwrap())
    }

    async fn running(&self) -> bool {
        self.agent().active
    }

    async fn restart(&self) -> bool {
        let mut agent = self.agent();
        agent.restarts += 1;
        if agent.restart_fails {
            return false;
        }
        agent.start();
        true
    }
}

impl AgentView for Fake {
    type LandLock = ();

    async fn read(&self, file: &Path) -> Option<String> {
        let mut agent = self.agent();
        if file == agent.paths.control.join("receipts/drained") {
            let fence = std::fs::read_to_string(agent.paths.control.join("fence")).ok()?;
            if !agent.drains {
                return None;
            }
            if !agent.drained_once {
                agent.drained_once = true;
                match agent.while_draining {
                    WhileDraining::Nothing => {}
                    WhileDraining::BehaviorChanges => agent.behavior_matches = false,
                    WhileDraining::RestartRequested => {
                        agent.restart_marker = Some("2:later".to_owned());
                    }
                    WhileDraining::LandStarts => agent.land_held = true,
                }
            }
            let receipt = serde_json::json!({
                "invocation": agent.invocation(),
                "token": fence.trim(),
            });
            return Some(receipt.to_string());
        }
        agent.files.get(file).cloned()
    }

    async fn resolve(&self, reference: &Reference) -> Option<Commit> {
        let agent = self.agent();
        match reference {
            Reference::Branch(branch) => agent.branches.get(branch).cloned(),
            Reference::Commit(commit) => {
                agent.packages.contains_key(commit).then(|| commit.clone())
            }
        }
    }

    async fn behavior_matches(&self, _boot: &Commit, _head: &Commit) -> bool {
        self.agent().behavior_matches
    }

    async fn package_json(&self, revision: &Commit) -> Option<Vec<u8>> {
        self.agent()
            .packages
            .get(revision)
            .map(|json| json.clone().into_bytes())
    }

    async fn restart_marker(&self) -> Option<String> {
        self.agent().restart_marker.clone()
    }

    async fn lock_land(&self) -> Option<()> {
        (!self.agent().land_held).then_some(())
    }

    /// The sandbox's scan (`PROCESS_SCAN`), over the computer's fake
    /// `/proc`. Not by running it: a fork while another test's lock file is
    /// open would hold that lock past its close.
    async fn scan_processes(&self, bundles: &Path, pids: &[u32]) -> Option<ProcessScan> {
        let proc = bundles.parent()?.join("proc");
        let mut scan = ProcessScan::default();
        for pid in pids {
            let process = proc.join(pid.to_string());
            let read = std::fs::read_link(process.join("exe")).and_then(|exe| {
                let cwd = std::fs::read_link(process.join("cwd"))?;
                let maps = std::fs::read_to_string(process.join("maps"))?;
                Ok((exe, cwd, maps))
            });
            let Ok((exe, cwd, maps)) = read else {
                if process.exists() {
                    scan.unreadable.push(*pid);
                } else {
                    scan.missing.push(*pid);
                }
                continue;
            };
            let mapped = maps
                .lines()
                .filter_map(|line| line.find('/').map(|start| PathBuf::from(&line[start..])));
            for path in [exe, cwd].into_iter().chain(mapped) {
                let version = path
                    .strip_prefix(bundles)
                    .ok()
                    .and_then(|inside| inside.components().next())
                    .and_then(|first| first.as_os_str().to_str())
                    .and_then(Commit::parse);
                scan.bundles.extend(version);
            }
        }
        Some(scan)
    }
}

impl BundleDownload for Fake {
    async fn download(&self, _url: &str, to: &Path) -> Result<(), DownloadError> {
        let bundle = {
            let mut agent = self.agent();
            agent.downloads += 1;
            agent.bundle.clone()
        };
        let bundle = bundle.ok_or(DownloadError::Failed("the request failed"))?;
        std::fs::write(to, bundle)?;
        Ok(())
    }
}

/// A runtime's files: its template and its muppet's API level.
fn write_runtime(root: &Path, muppet: &str) {
    std::fs::create_dir_all(root.join("node_modules/@macro-inc/muppet")).unwrap();
    std::fs::write(root.join("template.json"), TEMPLATE).unwrap();
    std::fs::write(
        root.join("node_modules/@macro-inc/muppet/package.json"),
        muppet,
    )
    .unwrap();
}

/// A bundle archive (zstd tar) of a runtime with this muppet, and its digest.
fn bundle_archive(muppet: &str) -> (Vec<u8>, String) {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, contents, mode) in [
        ("template.json", TEMPLATE, 0o644),
        ("node_modules/@macro-inc/muppet/package.json", muppet, 0o644),
        ("node_modules/.bin/tool", "#!/bin/sh\n", 0o755),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(mode);
        header.set_entry_type(tar::EntryType::Regular);
        builder
            .append_data(&mut header, path, contents.as_bytes())
            .unwrap();
    }
    let tar = builder.into_inner().unwrap();
    let archive = zstd::encode_all(tar.as_slice(), 0).unwrap();
    let digest = format!("{:x}", sha2::Sha256::digest(&archive));
    (archive, digest)
}

fn request(version: &str, digest: &str) -> RuntimeBundle {
    RuntimeBundle {
        version: version.to_owned(),
        digest: digest.to_owned(),
        url: format!(
            "{ORIGIN}/agent-runtime-bundles/{version}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
    }
}

/// A computer whose agent runs the `BASE` runtime, ready, with a brain on
/// `main` at `HEAD` and a last-good revision, and a compatible bundle in
/// the bucket.
struct Computer {
    directory: tempfile::TempDir,
    fake: Fake,
    transaction: RustTransaction<Fake, Fake, Fake>,
    digest: String,
}

impl Computer {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let paths = Paths {
            bundles: root.join("bundles"),
            control: root.join("control"),
            restart_lock: root.join("restart.lock"),
            bundle_origin: root.join("runtime-bucket-url"),
            image_system: root.join("system"),
            agent_cgroup: root.join("cgroup"),
            workspace: root.join("workspace"),
            last_good: root.join("workspace-state/last-good"),
            boot_head: root.join("workspace-state/boot-head"),
        };
        for directory in [
            &paths.bundles,
            &paths.control.join("receipts"),
            &paths.agent_cgroup,
        ] {
            std::fs::create_dir_all(directory).unwrap();
        }
        std::fs::create_dir_all(root.join("first-image")).unwrap();
        std::os::unix::fs::symlink(root.join("first-image"), &paths.image_system).unwrap();
        std::fs::write(&paths.bundle_origin, format!("{ORIGIN}\n")).unwrap();
        let base = paths.bundles.join(BASE);
        write_runtime(&base, MUPPET);
        std::fs::write(base.join("identity"), format!("{}\n", base_identity())).unwrap();
        std::os::unix::fs::symlink(BASE, paths.bundles.join("current")).unwrap();
        // Selected on this image.
        std::fs::write(
            paths.bundles.join("image-system"),
            format!("{}\n", root.join("first-image").display()),
        )
        .unwrap();
        let (archive, digest) = bundle_archive(MUPPET);

        let files = HashMap::from([
            (
                paths.workspace.join(".git/HEAD"),
                "ref: refs/heads/main\n".to_owned(),
            ),
            (paths.boot_head.clone(), format!("{HEAD}\n")),
            (paths.last_good.clone(), format!("{GOOD}\n")),
        ]);
        let mut agent = Agent {
            paths: paths.clone(),
            invocations: 0,
            active: false,
            restarts: 0,
            restart_fails: false,
            unready: HashSet::new(),
            drains: true,
            while_draining: WhileDraining::Nothing,
            drained_once: false,
            files,
            branches: HashMap::from([("refs/heads/main".to_owned(), commit(HEAD))]),
            packages: HashMap::from([
                (commit(HEAD), BEHAVIOR.to_owned()),
                (commit(GOOD), BEHAVIOR.to_owned()),
            ]),
            behavior_matches: true,
            restart_marker: Some("1:earlier".to_owned()),
            land_held: false,
            downloads: 0,
            bundle: Some(archive),
        };
        agent.start();
        let fake = Fake(Arc::new(Mutex::new(agent)));
        let mut transaction = RustTransaction::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            paths,
            TransactionTiming {
                drain: Duration::from_millis(300),
                ready: Duration::from_millis(300),
                poll: Duration::from_millis(5),
            },
        );
        transaction.proc = root.join("proc");
        Self {
            directory,
            fake,
            transaction,
            digest,
        }
    }

    /// A computer with no runtime yet (as made, or just after an image
    /// change), whose agent is therefore stopped.
    fn without_runtime() -> Self {
        let computer = Self::new();
        std::fs::remove_file(computer.path("bundles/current")).unwrap();
        std::fs::remove_dir_all(computer.path(&format!("bundles/{BASE}"))).unwrap();
        computer.agent().active = false;
        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    /// A process of the agent's, `pid` in `cgroup` (under the agent's),
    /// whose executable, working directory and maps name these paths.
    fn process(&self, cgroup: &str, pid: u32, exe: &Path, cwd: &Path, maps: &str) {
        let cgroup = self.path("cgroup").join(cgroup);
        std::fs::create_dir_all(&cgroup).unwrap();
        let mut procs = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(cgroup.join("cgroup.procs"))
            .unwrap();
        writeln!(procs, "{pid}").unwrap();
        let process = self.path(&format!("proc/{pid}"));
        std::fs::create_dir_all(&process).unwrap();
        std::os::unix::fs::symlink(exe, process.join("exe")).unwrap();
        std::os::unix::fs::symlink(cwd, process.join("cwd")).unwrap();
        std::fs::write(process.join("maps"), maps).unwrap();
    }

    fn agent(&self) -> MutexGuard<'_, Agent> {
        self.fake.agent()
    }

    async fn update(&self, bundle: &RuntimeBundle) -> (RuntimeOutcome, Vec<RuntimeUpdateProgress>) {
        let (sender, mut steps) = mpsc::unbounded_channel();
        let outcome = self.transaction.update(bundle, sender).await;
        let mut reported = Vec::new();
        while let Ok(step) = steps.try_recv() {
            reported.push(step);
        }
        (outcome, reported)
    }

    fn selection(&self) -> Option<String> {
        std::fs::read_link(self.path("bundles/current"))
            .ok()
            .map(|target| target.to_str().unwrap().to_owned())
    }

    /// The guest boots: `/run` is empty again and the agent not yet started,
    /// and the daemon's start recovers.
    async fn boot(&self) {
        let _ = std::fs::remove_file(self.path("control/guest-recovered"));
        self.agent().active = false;
        self.transaction.recover_before_start().await;
        self.transaction.recover().await;
    }

    /// Nothing of a transaction is left: no journal, fence or staging.
    fn assert_settled(&self) {
        assert!(!self.path("bundles/transaction.json").exists());
        assert!(!self.path("control/fence").exists());
        let staging = std::fs::read_dir(self.path("bundles"))
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_str().unwrap().starts_with(".stage."));
        assert!(!staging);
    }
}

/// Make sealed directories writable again, as root's are anyway: an
/// unprivileged test can't remove what's in a read-only directory. Not by
/// running `chmod`: a fork while another test's lock file is open would
/// hold that lock past its close.
fn writable(path: &Path) {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return;
    };
    if metadata.is_dir() {
        let mode = metadata.permissions().mode() | 0o700;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        for entry in std::fs::read_dir(path).unwrap() {
            writable(&entry.unwrap().path());
        }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        writable(self.directory.path());
    }
}

fn base_identity() -> String {
    format!("{BASE}:{}", "b".repeat(64))
}

fn finished(result: GuestRuntimeOutcome, from: Option<&str>) -> RuntimeOutcome {
    RuntimeOutcome::Finished {
        result,
        from: from.map(str::to_owned),
    }
}

#[tokio::test]
async fn an_update_downloads_checks_drains_switches_and_restarts_ready() {
    let computer = Computer::new();
    let (outcome, steps) = computer.update(&request(VERSION, &computer.digest)).await;

    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );
    assert_eq!(
        steps,
        [
            RuntimeUpdateProgress::Replacing {
                from: BASE.to_owned()
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
        ]
    );
    assert_eq!(computer.selection().as_deref(), Some(VERSION));
    assert_eq!(computer.transaction.selected().as_deref(), Some(VERSION));
    computer.assert_settled();
    {
        let agent = computer.agent();
        assert_eq!(agent.restarts, 1);
        assert_eq!(agent.downloads, 1);
    }

    // The bundle is staged read-only, with its identity, executables kept.
    let staged = computer.path(&format!("bundles/{VERSION}"));
    assert_eq!(
        std::fs::read_to_string(staged.join("identity")).unwrap(),
        format!("{VERSION}:{}\n", computer.digest)
    );
    let mode = |path: &str| {
        std::fs::metadata(staged.join(path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("template.json"), 0o444);
    assert_eq!(mode("node_modules/.bin/tool"), 0o555);
    assert_eq!(mode("node_modules"), 0o555);
    // The downloaded archive went with its staging directory, and with no
    // process of the agent's left on it, the retired runtime went too.
    assert!(!computer.path(&format!("bundles/{BASE}")).exists());

    // Asked again: already ready, no download, no restart.
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(VERSION))
    );
    let agent = computer.agent();
    assert_eq!((agent.restarts, agent.downloads), (1, 1));
}

#[tokio::test]
async fn bundles_download_only_from_the_recorded_origin() {
    let computer = Computer::new();
    for url in [
        format!(
            "https://other.s3.amazonaws.com/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=x"
        ),
        format!(
            "http://bucket.s3.us-east-1.amazonaws.com/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=x"
        ),
        format!("{ORIGIN}:8443/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=x"),
        format!(
            "{ORIGIN}/prefix/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=x"
        ),
    ] {
        let bundle = RuntimeBundle {
            url,
            ..request(VERSION, &computer.digest)
        };
        let (outcome, steps) = computer.update(&bundle).await;
        assert_eq!(
            outcome,
            finished(
                GuestRuntimeOutcome::Refused {
                    reason: RuntimeRefusal::NotFromBundleOrigin
                },
                None
            )
        );
        assert!(steps.is_empty());
    }

    // A computer whose enrollment named no origin downloads from none.
    std::fs::remove_file(computer.path("runtime-bucket-url")).unwrap();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::NoBundleOrigin
            },
            None
        )
    );

    // A local stack's plain-http origin, exactly.
    std::fs::write(
        computer.path("runtime-bucket-url"),
        "http://localstack:4566/local-teammate-runtime\n",
    )
    .unwrap();
    let local = RuntimeBundle {
        url: format!(
            "http://localstack:4566/local-teammate-runtime/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=x"
        ),
        ..request(VERSION, &computer.digest)
    };
    let (outcome, _) = computer.update(&local).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );

    let agent = computer.agent();
    assert_eq!((agent.downloads, agent.restarts), (1, 1));
}

#[tokio::test]
async fn a_digest_mismatch_or_failed_download_changes_nothing() {
    let computer = Computer::new();
    let zeros = "0".repeat(64);
    let (outcome, _) = computer.update(&request(VERSION, &zeros)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::DigestMismatch
            },
            Some(BASE)
        )
    );
    assert!(!computer.path(&format!("bundles/{VERSION}")).exists());

    computer.agent().bundle = None;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::DownloadFailed
            },
            Some(BASE)
        )
    );

    computer.assert_settled();
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    assert_eq!(computer.agent().restarts, 0);
}

#[tokio::test]
async fn a_version_staged_with_another_digest_is_refused() {
    let computer = Computer::new();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );

    let (outcome, _) = computer.update(&request(VERSION, &"0".repeat(64))).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::StagedWithAnotherDigest
            },
            Some(VERSION)
        )
    );
    assert_eq!(computer.agent().restarts, 1);
}

#[tokio::test]
async fn an_update_needs_an_installed_runtime() {
    let computer = Computer::without_runtime();
    computer.agent().start();
    let (outcome, steps) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::NotInstalled
            },
            None
        )
    );
    assert!(steps.is_empty());
    assert_eq!(computer.selection(), None);
    let agent = computer.agent();
    assert_eq!((agent.downloads, agent.restarts), (0, 0));
}

#[tokio::test]
async fn an_incompatible_behavior_refuses_before_fencing() {
    // The bundle's muppet is older than the brain asks for.
    let computer = Computer::new();
    let (archive, digest) = bundle_archive(OLD_MUPPET);
    computer.agent().bundle = Some(archive);
    let (outcome, steps) = computer.update(&request(VERSION, &digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Incompatible {}, Some(BASE))
    );
    assert!(!steps.contains(&RuntimeUpdateProgress::Fenced {}));

    // So is a last-good revision that isn't one.
    let computer = Computer::new();
    let last_good = computer.agent().paths.last_good.clone();
    computer
        .agent()
        .files
        .insert(last_good, "--not-a-revision\n".to_owned());
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Incompatible {}, Some(BASE))
    );

    computer.assert_settled();
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    assert_eq!(computer.agent().restarts, 0);
}

#[tokio::test]
async fn an_agent_without_a_ready_baseline_is_refused() {
    // Inactive.
    let computer = Computer::new();
    computer.agent().active = false;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::AgentInactive
            },
            Some(BASE)
        )
    );

    // Running, but its receipt is another invocation's.
    let computer = Computer::new();
    computer.agent().invocations += 1;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::NoReadinessReceipt
            },
            Some(BASE)
        )
    );

    // Its work tree differs from the revision it booted.
    let computer = Computer::new();
    computer.agent().behavior_matches = false;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::LiveBehaviorDiffersFromHead
            },
            Some(BASE)
        )
    );

    computer.assert_settled();
    assert_eq!(computer.agent().restarts, 0);
}

#[tokio::test]
async fn work_that_does_not_drain_is_busy_and_releases_the_fence() {
    let computer = Computer::new();
    computer.agent().drains = false;
    let (outcome, steps) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(outcome, finished(GuestRuntimeOutcome::Busy {}, Some(BASE)));
    assert!(steps.contains(&RuntimeUpdateProgress::Fenced {}));
    computer.assert_settled();
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    assert_eq!(computer.agent().restarts, 0);
}

#[tokio::test]
async fn what_changes_while_draining_stops_the_switch() {
    for (change, result) in [
        (
            WhileDraining::BehaviorChanges,
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::BehaviorChangedWhileDraining,
            },
        ),
        (
            WhileDraining::RestartRequested,
            GuestRuntimeOutcome::Busy {},
        ),
        (WhileDraining::LandStarts, GuestRuntimeOutcome::Busy {}),
    ] {
        let computer = Computer::new();
        computer.agent().while_draining = change;
        let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
        assert_eq!(outcome, finished(result, Some(BASE)), "{change:?}");
        computer.assert_settled();
        assert_eq!(computer.selection().as_deref(), Some(BASE), "{change:?}");
        assert_eq!(computer.agent().restarts, 0, "{change:?}");
    }

    // An agent restart under way holds the restart lock.
    let computer = Computer::new();
    let restart = std::fs::File::create(computer.path("restart.lock")).unwrap();
    restart.lock().unwrap();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(outcome, finished(GuestRuntimeOutcome::Busy {}, Some(BASE)));
    computer.assert_settled();
}

#[tokio::test]
async fn a_candidate_that_is_not_ready_rolls_back() {
    let computer = Computer::new();
    let identity = format!("{VERSION}:{}", computer.digest);
    computer.agent().unready.insert(identity);
    let (outcome, steps) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::RolledBack {}, Some(BASE))
    );
    assert!(steps.contains(&RuntimeUpdateProgress::Restarted {}));
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();
    // The candidate, then the previous runtime.
    assert_eq!(computer.agent().restarts, 2);
}

#[tokio::test]
async fn a_previous_runtime_that_is_not_ready_either_is_a_failed_rollback() {
    let computer = Computer::new();
    let identity = format!("{VERSION}:{}", computer.digest);
    computer.agent().unready.extend([identity, base_identity()]);
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::RollbackFailed {}, Some(BASE))
    );
    // The previous runtime is selected all the same.
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();

    // A restart systemd refuses keeps the journal for the next try, and
    // releases the agent's queued work.
    let computer = Computer::new();
    computer.agent().restart_fails = true;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::RollbackFailed {}, Some(BASE))
    );
    assert!(computer.path("bundles/transaction.json").exists());
    assert!(!computer.path("control/fence").exists());

    // The next update reconciles it first, and runs nothing itself.
    computer.agent().restart_fails = false;
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(outcome, RuntimeOutcome::Busy {});
    computer.assert_settled();
    assert_eq!(computer.selection().as_deref(), Some(BASE));
}

#[tokio::test]
async fn another_transaction_holding_the_lock_is_busy() {
    let computer = Computer::new();
    let lock = std::fs::File::create(computer.path("bundles/lock")).unwrap();
    lock.lock().unwrap();
    let (outcome, steps) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(outcome, RuntimeOutcome::Busy {});
    assert!(steps.is_empty());
}

/// The journal a transaction interrupted after its switch leaves: the
/// candidate selected and the fence up.
fn interrupted(computer: &Computer, invocation: &str) {
    let staged = computer.path(&format!("bundles/{VERSION}"));
    write_runtime(&staged, MUPPET);
    std::fs::write(
        staged.join("identity"),
        format!("{VERSION}:{}\n", computer.digest),
    )
    .unwrap();
    std::fs::remove_file(computer.path("bundles/current")).unwrap();
    std::os::unix::fs::symlink(VERSION, computer.path("bundles/current")).unwrap();
    let journal = Journal {
        previous: Selection::Bundle(commit(BASE)),
        head: HEAD.to_owned(),
        invocation: invocation.to_owned(),
        token: "0193f0c4-5b6a-7c00-8d2e-00000000b001".to_owned(),
        phase: JournalPhase::Swapping,
    };
    std::fs::write(
        computer.path("bundles/transaction.json"),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    std::fs::write(
        computer.path("control/fence"),
        "0193f0c4-5b6a-7c00-8d2e-00000000b001\n",
    )
    .unwrap();
    // The image the selection was made on.
    std::fs::write(
        computer.path("bundles/image-system"),
        format!("{}\n", computer.path("first-image").display()),
    )
    .unwrap();
}

#[tokio::test]
async fn an_interrupted_update_is_rolled_back_when_the_daemon_starts() {
    let computer = Computer::new();
    let invocation = computer.agent().invocation();
    interrupted(&computer, &invocation);

    computer.transaction.recover().await;
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();
    // The agent restarted on the previous runtime and came up ready.
    assert_eq!(computer.agent().restarts, 1);
    assert!(!computer.path("control/replay-schedules").exists());
    // The inspection's view of the agent's checkout is in place.
    assert_eq!(
        std::fs::read_to_string(computer.path("control/inspection.git/HEAD")).unwrap(),
        "ref: refs/heads/runtime-inspection\n"
    );
    assert_eq!(
        std::fs::read_link(computer.path("control/inspection.git/objects")).unwrap(),
        computer.path("workspace/.git/objects")
    );
}

#[tokio::test]
async fn a_restarted_daemon_leaves_the_rollback_to_its_serve_never_its_start() {
    // The daemon died mid-update after this boot's first recovery. Its
    // unit's ExecStartPre must not restart the agent (whose unit is ordered
    // after the daemon's: the restart would wait on the daemon's own start);
    // `serve` rolls back once the unit has started.
    let computer = Computer::new();
    computer.boot().await;
    let invocation = computer.agent().invocation();
    interrupted(&computer, &invocation);

    computer.transaction.recover_before_start().await;
    assert!(computer.path("bundles/transaction.json").exists());
    assert_eq!(computer.agent().restarts, 0);

    computer.transaction.recover().await;
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();
    assert_eq!(computer.agent().restarts, 1);
}

#[tokio::test]
async fn after_boot_a_stopped_agent_is_restarted_on_the_restored_runtime() {
    // The daemon restarts after this boot's first recovery, with the agent
    // failed on the candidate: not a boot, so the agent is started again.
    let computer = Computer::new();
    computer.boot().await;
    let invocation = computer.agent().invocation();
    interrupted(&computer, &invocation);

    computer.transaction.recover().await;
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();
    assert_eq!(computer.agent().restarts, 1);
    assert!(computer.agent().active);
}

#[tokio::test]
async fn at_boot_an_interrupted_update_restores_the_selection_the_agent_starts_on() {
    let computer = Computer::new();
    let invocation = computer.agent().invocation();
    interrupted(&computer, &invocation);
    computer.agent().active = false;

    computer.transaction.recover_before_start().await;
    assert_eq!(computer.selection().as_deref(), Some(BASE));
    computer.assert_settled();
    assert_eq!(computer.agent().restarts, 0);
    // The fenced process may have had a schedule due: the next start
    // replays it once.
    assert_eq!(
        std::fs::read_to_string(computer.path("control/replay-schedules")).unwrap(),
        "0193f0c4-5b6a-7c00-8d2e-00000000b001\n"
    );
    // With the agent's cgroup empty, the retired bundle is pruned.
    assert!(!computer.path(&format!("bundles/{VERSION}")).exists());
}

#[tokio::test]
async fn an_update_interrupted_before_its_restart_only_releases_the_fence() {
    let computer = Computer::new();
    let invocation = computer.agent().invocation();
    interrupted(&computer, &invocation);
    let mut journal: Journal =
        serde_json::from_slice(&std::fs::read(computer.path("bundles/transaction.json")).unwrap())
            .unwrap();
    journal.phase = JournalPhase::Draining;
    std::fs::write(
        computer.path("bundles/transaction.json"),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    std::fs::remove_file(computer.path("bundles/current")).unwrap();

    computer.transaction.recover().await;
    computer.assert_settled();
    assert_eq!(computer.agent().restarts, 0);
}

#[tokio::test]
async fn an_image_change_resets_the_selection_at_boot() {
    // The first boot records the image.
    let computer = Computer::new();
    computer.boot().await;
    computer.agent().start();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );
    // The same image keeps the selection, at boot and on a daemon restart.
    computer.boot().await;
    assert_eq!(computer.selection().as_deref(), Some(VERSION));
    computer.transaction.recover().await;
    assert_eq!(computer.selection().as_deref(), Some(VERSION));

    // Only a boot resets it: a daemon restart under a new system doesn't.
    std::fs::create_dir_all(computer.path("next-image")).unwrap();
    std::fs::remove_file(computer.path("system")).unwrap();
    std::os::unix::fs::symlink(computer.path("next-image"), computer.path("system")).unwrap();
    computer.transaction.recover().await;
    assert_eq!(computer.selection().as_deref(), Some(VERSION));

    // A process still in the agent's cgroup keeps the bundle it runs from.
    computer.process(
        "",
        4242,
        &computer.path(&format!("bundles/{VERSION}/node_modules/.bin/tool")),
        &computer.path("workspace"),
        "",
    );
    computer.boot().await;
    assert_eq!(computer.selection(), None);
    assert_eq!(computer.transaction.selected(), None);
    assert!(computer.path(&format!("bundles/{VERSION}")).exists());
    assert_eq!(
        std::fs::read_to_string(computer.path("bundles/image-system")).unwrap(),
        format!("{}\n", computer.path("next-image").display())
    );

    // Once it has exited, it goes.
    std::fs::remove_file(computer.path("cgroup/cgroup.procs")).unwrap();
    std::fs::remove_dir_all(computer.path("proc/4242")).unwrap();
    writable(&computer.path("bundles"));
    computer.boot().await;
    assert!(!computer.path(&format!("bundles/{VERSION}")).exists());
}

#[tokio::test]
async fn an_update_keeps_a_retired_bundle_an_agent_process_still_runs_from() {
    // Children of earlier runtimes outlive the agent's restart: one runs
    // the base runtime's executable, one in a cgroup below the agent's maps
    // a file of another retired bundle, and one listed has already exited.
    let computer = Computer::new();
    let other = computer.path(&format!("bundles/{OTHER_VERSION}"));
    write_runtime(&other, MUPPET);
    let unused = computer.path(&format!("bundles/{GOOD}"));
    write_runtime(&unused, MUPPET);
    computer.process(
        "",
        4242,
        &computer.path(&format!("bundles/{BASE}/bin/bun")),
        &computer.path("workspace"),
        "",
    );
    computer.process(
        "browser",
        4343,
        Path::new("/usr/bin/node"),
        Path::new("/"),
        &format!(
            "55d0c3a00000-55d0c3a21000 r--p 00000000 fd:01 1234     /usr/bin/node\n\
             7f1c2b400000-7f1c2b600000 r-xp 00000000 fd:01 5678     {}/node_modules/addon.node\n\
             7ffd4e3f0000-7ffd4e411000 rw-p 00000000 00:00 0        [stack]\n",
            other.display()
        ),
    );
    writeln!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(computer.path("cgroup/cgroup.procs"))
            .unwrap(),
        "4444"
    )
    .unwrap();

    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );
    assert!(computer.path(&format!("bundles/{BASE}")).exists());
    assert!(other.exists());
    assert!(!unused.exists());

    // Once they exit, the next transaction prunes what they kept.
    std::fs::remove_dir_all(computer.path("cgroup/browser")).unwrap();
    std::fs::remove_file(computer.path("cgroup/cgroup.procs")).unwrap();
    std::fs::remove_dir_all(computer.path("proc")).unwrap();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(VERSION))
    );
    assert!(!computer.path(&format!("bundles/{BASE}")).exists());
    assert!(!other.exists());
    assert!(computer.path(&format!("bundles/{VERSION}")).exists());
}

#[tokio::test]
async fn a_process_the_agent_cannot_read_keeps_every_retired_bundle() {
    // A non-dumpable process refuses its exe and maps even to its own user.
    let computer = Computer::new();
    let unused = computer.path(&format!("bundles/{GOOD}"));
    write_runtime(&unused, MUPPET);
    std::fs::write(computer.path("cgroup/cgroup.procs"), "5151\n").unwrap();
    std::fs::create_dir_all(computer.path("proc/5151")).unwrap();
    std::fs::write(computer.path("proc/5151/exe"), "").unwrap();

    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(BASE))
    );
    assert!(computer.path(&format!("bundles/{BASE}")).exists());
    assert!(unused.exists());

    // Exited (gone from `/proc` too), it keeps nothing.
    std::fs::remove_dir_all(computer.path("proc/5151")).unwrap();
    let (outcome, _) = computer.update(&request(VERSION, &computer.digest)).await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Applied {}, Some(VERSION))
    );
    assert!(!computer.path(&format!("bundles/{BASE}")).exists());
    assert!(!unused.exists());
}

#[test]
fn a_process_scan_is_parsed_strictly() {
    let scan = ProcessScan::parse(
        format!("used {BASE}\nused .stage.x\nunreadable 12\nmissing 13\n").as_bytes(),
    )
    .unwrap();
    assert_eq!(scan.bundles, HashSet::from([commit(BASE)]));
    assert_eq!(scan.unreadable, [12]);
    assert_eq!(scan.missing, [13]);
    assert_eq!(ProcessScan::parse(b"used\n"), None);
    assert_eq!(ProcessScan::parse(b"unreadable twelve\n"), None);
    assert_eq!(ProcessScan::parse(b"error 1\n"), None);
}

#[tokio::test]
async fn install_selects_a_first_runtime_and_starts_the_agent() {
    // A running agent's runtime is updated, not installed.
    let computer = Computer::without_runtime();
    computer.agent().start();
    let outcome = computer
        .transaction
        .install(&request(VERSION, &computer.digest))
        .await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::AgentRunning
            },
            None
        )
    );

    computer.agent().active = false;
    let outcome = computer
        .transaction
        .install(&request(VERSION, &computer.digest))
        .await;
    assert_eq!(outcome, finished(GuestRuntimeOutcome::Applied {}, None));
    assert_eq!(computer.selection().as_deref(), Some(VERSION));
    computer.assert_settled();
    // The agent waited for a selection: it starts on it.
    assert_eq!(computer.agent().restarts, 1);
    assert!(computer.agent().active);

    // Again, with the agent running on it: already installed.
    let outcome = computer
        .transaction
        .install(&request(VERSION, &computer.digest))
        .await;
    assert_eq!(outcome, finished(GuestRuntimeOutcome::Applied {}, None));
    assert_eq!(computer.agent().restarts, 1);

    // Another, even with the agent stopped, is an update's job.
    computer.agent().active = false;
    let outcome = computer
        .transaction
        .install(&request(OTHER_VERSION, &computer.digest))
        .await;
    assert_eq!(
        outcome,
        finished(
            GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::AlreadyInstalled
            },
            None
        )
    );
    assert_eq!(computer.agent().downloads, 1);
}

#[tokio::test]
async fn install_checks_a_brain_that_survived_on_the_data_disk() {
    let computer = Computer::without_runtime();
    let (archive, digest) = bundle_archive(OLD_MUPPET);
    computer.agent().bundle = Some(archive);
    let outcome = computer
        .transaction
        .install(&request(VERSION, &digest))
        .await;
    assert_eq!(
        outcome,
        finished(GuestRuntimeOutcome::Incompatible {}, None)
    );
    assert_eq!(computer.selection(), None);

    // With no checkout yet there is nothing to check.
    let head = computer.agent().paths.workspace.join(".git/HEAD");
    computer.agent().files.remove(&head);
    let outcome = computer
        .transaction
        .install(&request(VERSION, &digest))
        .await;
    assert_eq!(outcome, finished(GuestRuntimeOutcome::Applied {}, None));
}

#[test]
fn head_names_a_branch_or_a_commit() {
    assert_eq!(
        parse_head("ref: refs/heads/main"),
        Some(Reference::Branch("refs/heads/main".to_owned()))
    );
    assert_eq!(parse_head(HEAD), Some(Reference::Commit(commit(HEAD))));
    for head in [
        "ref: refs/tags/v1",
        "ref: refs/heads/main\nmore",
        "ref:refs/heads/main",
        "11111",
        "--not-a-revision",
        "",
    ] {
        assert_eq!(parse_head(head), None, "{head:?}");
    }
}

#[test]
fn behavior_is_compatible_with_its_template_and_muppet_api() {
    let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
    let template = json(TEMPLATE);
    let muppet = json(MUPPET);
    for (behavior, compatible) in [
        (BEHAVIOR, true),
        // No API asked for is level 0.
        (r#"{"dependencies":{"x":"1.0.0"}}"#, true),
        (r#"{"muppetApi":5,"dependencies":{"x":"1.0.0"}}"#, false),
        (r#"{"muppetApi":null,"dependencies":{"x":"1.0.0"}}"#, false),
        (r#"{"muppetApi":2.5,"dependencies":{"x":"1.0.0"}}"#, false),
        (r#"{"muppetApi":-1,"dependencies":{"x":"1.0.0"}}"#, false),
        (r#"{"muppetApi":4,"dependencies":{"x":"2.0.0"}}"#, false),
        (
            r#"{"muppetApi":4,"dependencies":{"x":"1.0.0"},"overrides":{}}"#,
            false,
        ),
        // Other fields are the brain's own.
        (
            r#"{"muppetApi":4,"dependencies":{"x":"1.0.0"},"scripts":{"a":"b"}}"#,
            true,
        ),
        ("[]", false),
    ] {
        assert_eq!(
            compatible_package(&json(behavior), &template, &muppet),
            compatible,
            "{behavior}"
        );
    }
    assert!(!compatible_package(
        &json(BEHAVIOR),
        &template,
        &json(r#"{"apiLevel":"4"}"#)
    ));
}

/// A zstd tar of one entry.
fn single_entry(path: &str, kind: tar::EntryType, mode: u32, link: Option<&str>) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(kind);
    header.set_mode(mode);
    header.set_size(if kind.is_file() { 2 } else { 0 });
    // Header::set_path refuses `..`; write the name field directly.
    let name = &mut header.as_old_mut().name;
    name[..path.len()].copy_from_slice(path.as_bytes());
    if let Some(link) = link {
        header.set_link_name(link).unwrap();
    }
    header.set_cksum();
    let data: &[u8] = if kind.is_file() { b"x\n" } else { b"" };
    builder.append(&header, data).unwrap();
    zstd::encode_all(builder.into_inner().unwrap().as_slice(), 0).unwrap()
}

#[test]
fn archives_extract_nothing_through_their_own_symlinks() {
    // `a/b` leads to the root, so `a/b/c -> ../../etc` would land there
    // and point out of the bundle, though its path counts two levels deep.
    let mut builder = tar::Builder::new(Vec::new());
    for (path, link) in [("a/b", ".."), ("a/b/c", "../../etc")] {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_mode(0o777);
        header.set_size(0);
        builder.append_link(&mut header, path, link).unwrap();
    }
    let archive_bytes = zstd::encode_all(builder.into_inner().unwrap().as_slice(), 0).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("archive");
    std::fs::write(&archive, archive_bytes).unwrap();
    let extracted = archive::extract(&archive, &directory.path().join("out"));
    assert!(
        matches!(extracted, Err(ArchiveError::Entry(_))),
        "{extracted:?}"
    );
    assert!(std::fs::symlink_metadata(directory.path().join("out/c")).is_err());
}

#[test]
fn archives_extract_only_what_stays_inside_them() {
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("archive");
    for (entry, allowed) in [
        (
            single_entry("a/file", tar::EntryType::Regular, 0o644, None),
            true,
        ),
        (
            single_entry("a/link", tar::EntryType::Symlink, 0o777, Some("../b")),
            true,
        ),
        (
            single_entry("a/out", tar::EntryType::Symlink, 0o777, Some("../../etc")),
            false,
        ),
        (
            single_entry("a/abs", tar::EntryType::Symlink, 0o777, Some("/etc/passwd")),
            false,
        ),
        (
            single_entry("../up", tar::EntryType::Regular, 0o644, None),
            false,
        ),
        (
            single_entry("a/setuid", tar::EntryType::Regular, 0o4755, None),
            false,
        ),
        (
            single_entry("a/hard", tar::EntryType::Link, 0o644, Some("a/file")),
            false,
        ),
        (
            single_entry("a/fifo", tar::EntryType::Fifo, 0o644, None),
            false,
        ),
    ] {
        std::fs::File::create(&archive)
            .unwrap()
            .write_all(&entry)
            .unwrap();
        let destination = directory.path().join("out");
        let _ = std::fs::remove_dir_all(&destination);
        let extracted = archive::extract(&archive, &destination);
        assert_eq!(extracted.is_ok(), allowed, "{extracted:?}");
        if !allowed {
            assert!(
                matches!(extracted, Err(ArchiveError::Entry(_))),
                "{extracted:?}"
            );
        }
    }
}

#[test]
fn an_extracted_bundle_is_dropped_from_the_page_cache_file_by_file() {
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("archive");
    std::fs::write(&archive, bundle_archive(MUPPET).0).unwrap();
    let runtime = directory.path().join("runtime");
    archive::extract(&archive, &runtime).unwrap();
    std::os::unix::fs::symlink("template.json", runtime.join("link")).unwrap();
    archive::seal_contents(&runtime).unwrap();

    // Its three files, sealed read-only, not the symlink or directories.
    assert_eq!(archive::drop_from_cache(&runtime).unwrap(), 3);
    assert_eq!(
        std::fs::read_to_string(runtime.join("template.json")).unwrap(),
        TEMPLATE
    );
    writable(&runtime);
}
