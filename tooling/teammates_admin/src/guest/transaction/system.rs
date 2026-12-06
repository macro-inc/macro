//! The transaction's boundaries on a computer: systemd through `systemctl`
//! and `systemd-run` (zbus is not a workspace dependency), the agent's view
//! through a sandboxed transient unit, and the bundle bucket over HTTP.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};

use super::agent::{PROCESS_SCAN, ProcessScan};
use super::bundles::Bundles;
use super::{
    AgentService, AgentView, BundleDownload, Commit, DownloadError, Invocation, Paths, Reference,
    RustTransaction, TransactionTiming,
};

/// How long systemd may take to restart the agent.
const RESTART_LIMIT: Duration = Duration::from_secs(100);
/// The largest bundle downloaded.
const DOWNLOAD_LIMIT: u64 = 512 * 1024 * 1024;
/// How long a download may take.
const DOWNLOAD_TIME: Duration = Duration::from_secs(100);
/// The largest file the view reads.
const READ_LIMIT: usize = 4096;
/// The largest `package.json` the view reads.
const PACKAGE_LIMIT: usize = 1024 * 1024;
/// The largest output of a scan of the agent's processes: a line per
/// process it couldn't read or see, and one per bundle in use.
const SCAN_LIMIT: usize = 64 * 1024;
/// How long the view waits for the land lock.
const LAND_LOCK_TIME: Duration = Duration::from_secs(5);

/// The transaction on this computer.
pub(crate) type DaemonTransaction = RustTransaction<Systemctl, Sandbox, HttpBundles>;

/// What `_agent.nix` gives the daemon (`--runtime-transaction`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TransactionConfig {
    /// The agent's service, `macro-agent.service`.
    pub agent_unit: String,
    pub paths: Paths,
    /// The marker a land touches to ask for a restart.
    pub restart_marker: PathBuf,
    pub inspection: InspectionConfig,
}

/// How the agent's view runs.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InspectionConfig {
    /// `--property=…` arguments for its transient unit: the agent's user,
    /// home and boundaries, no network, no namespaces.
    pub properties: Vec<String>,
    /// Its `PATH`: git, coreutils, util-linux and a shell.
    pub path: String,
    /// `env`, by absolute path.
    pub env: PathBuf,
}

impl TransactionConfig {
    pub fn load(path: &Path) -> Result<Self, rootcause::Report> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    pub fn transaction(self) -> Result<DaemonTransaction, rootcause::Report> {
        let workspace = self.paths.workspace.clone();
        let view = Sandbox {
            properties: self.inspection.properties,
            path: self.inspection.path,
            env: self.inspection.env,
            git_metadata: Bundles::git_metadata(&self.paths.control),
            land_lock: workspace.join("state/run/heartbeat/git.lock"),
            restart_marker: self.restart_marker,
            workspace,
        };
        Ok(RustTransaction::new(
            Systemctl {
                unit: self.agent_unit,
            },
            view,
            HttpBundles::new()?,
            self.paths,
            TransactionTiming::DEFAULT,
        ))
    }
}

/// The agent's service through `systemctl`.
pub(crate) struct Systemctl {
    unit: String,
}

impl Systemctl {
    async fn property(&self, name: &str) -> Option<String> {
        let output = tokio::process::Command::new("systemctl")
            .args(["show", "-P", name, &self.unit])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .await
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}

impl AgentService for Systemctl {
    async fn invocation(&self) -> Option<Invocation> {
        if self.property("ActiveState").await.as_deref() != Some("active") {
            return None;
        }
        Invocation::parse(&self.property("InvocationID").await?)
    }

    async fn running(&self) -> bool {
        // Unknown counts as running: nothing is installed under it.
        !matches!(
            self.property("ActiveState").await.as_deref(),
            Some("inactive" | "failed")
        )
    }

    async fn restart(&self) -> bool {
        let restart = tokio::process::Command::new("systemctl")
            .args(["restart", &self.unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(
            tokio::time::timeout(RESTART_LIMIT, restart).await,
            Ok(Ok(status)) if status.success()
        )
    }
}

/// The agent's view: each read runs as the agent in a transient unit with
/// its home and privilege boundaries, no network and no namespaces, so root
/// never follows the agent's symlinks or runs its git configuration.
pub(crate) struct Sandbox {
    properties: Vec<String>,
    path: String,
    env: PathBuf,
    workspace: PathBuf,
    git_metadata: PathBuf,
    restart_marker: PathBuf,
    land_lock: PathBuf,
}

/// The land lock, held by an agent process until its stdin closes.
pub(crate) struct LandLock {
    _holder: tokio::process::Child,
    _stdin: tokio::process::ChildStdin,
}

impl Sandbox {
    fn command(&self, program: &[&OsStr]) -> tokio::process::Command {
        let mut index = OsString::from("GIT_INDEX_FILE=");
        index.push(self.workspace.join(".git/index"));
        let mut command = tokio::process::Command::new("systemd-run");
        command
            .args([
                "--quiet",
                "--pipe",
                "--wait",
                "--collect",
                "--expand-environment=no",
                "--description=Macro agent runtime inspection",
                "--property=Type=exec",
            ])
            .args(&self.properties)
            .arg("--")
            .arg(&self.env)
            .arg("-i")
            .arg(format!("PATH={}", self.path))
            .args([
                "HOME=/var/empty",
                "GIT_CONFIG_GLOBAL=/dev/null",
                "GIT_CONFIG_NOSYSTEM=1",
                "GIT_OPTIONAL_LOCKS=0",
            ])
            .arg(index)
            .args(program)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// Run `program` as the agent; its stdout up to `limit`, if it succeeded.
    async fn run(&self, program: &[&OsStr], limit: usize) -> Option<Vec<u8>> {
        let mut child = self.command(program).stdout(Stdio::piped()).spawn().ok()?;
        let stdout = child.stdout.take()?;
        let mut output = Vec::new();
        let read = stdout.take(limit as u64 + 1).read_to_end(&mut output).await;
        let status = child.wait().await.ok()?;
        (read.is_ok() && status.success() && output.len() <= limit).then_some(output)
    }

    async fn git(&self, arguments: &[&OsStr], limit: usize) -> Option<Vec<u8>> {
        let mut git_dir = OsString::from("--git-dir=");
        git_dir.push(&self.git_metadata);
        let mut work_tree = OsString::from("--work-tree=");
        work_tree.push(&self.workspace);
        let mut safe_workspace = OsString::from("safe.directory=");
        safe_workspace.push(&self.workspace);
        let mut safe_metadata = OsString::from("safe.directory=");
        safe_metadata.push(&self.git_metadata);
        let mut program: Vec<&OsStr> = vec![
            OsStr::new("timeout"),
            OsStr::new("5"),
            OsStr::new("git"),
            OsStr::new("--no-pager"),
            &git_dir,
            &work_tree,
            OsStr::new("-c"),
            &safe_workspace,
            OsStr::new("-c"),
            &safe_metadata,
            OsStr::new("-c"),
            OsStr::new("core.fsmonitor=false"),
            OsStr::new("-c"),
            OsStr::new("core.hooksPath=/dev/null"),
        ];
        program.extend_from_slice(arguments);
        self.run(&program, limit).await
    }

    async fn diff_quiet(&self, revisions: &[&str]) -> bool {
        let mut arguments: Vec<&OsStr> = [
            "diff",
            "--quiet",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
        ]
        .iter()
        .map(OsStr::new)
        .collect();
        arguments.extend(revisions.iter().map(OsStr::new));
        arguments.extend(["--", ".", ":(exclude)state"].iter().map(OsStr::new));
        self.git(&arguments, 0).await.is_some()
    }
}

impl AgentView for Sandbox {
    type LandLock = LandLock;

    async fn read(&self, file: &Path) -> Option<String> {
        // Nothing but a small regular file the agent can see; a FIFO or a
        // stalled read ends within the timeout.
        let script = r#"test -f "$1" && test ! -L "$1" && exec head -c 4097 -- "$1""#;
        let program = [
            OsStr::new("timeout"),
            OsStr::new("2"),
            OsStr::new("sh"),
            OsStr::new("-c"),
            OsStr::new(script),
            OsStr::new("sh"),
            file.as_os_str(),
        ];
        String::from_utf8(self.run(&program, READ_LIMIT).await?).ok()
    }

    async fn resolve(&self, reference: &Reference) -> Option<Commit> {
        let name = match reference {
            Reference::Branch(branch) => {
                self.git(&[OsStr::new("check-ref-format"), OsStr::new(branch)], 0)
                    .await?;
                branch.as_str()
            }
            Reference::Commit(commit) => commit.as_str(),
        };
        let commit = format!("{name}^{{commit}}");
        let resolved = self
            .git(
                &[
                    OsStr::new("rev-parse"),
                    OsStr::new("--verify"),
                    OsStr::new("--end-of-options"),
                    OsStr::new(&commit),
                ],
                READ_LIMIT,
            )
            .await?;
        Commit::parse(String::from_utf8(resolved).ok()?.trim_end())
    }

    async fn behavior_matches(&self, boot: &Commit, head: &Commit) -> bool {
        // The heartbeat commits memory after normal wakes, even during an
        // update: compare behavior apart from persisted state, between the
        // commits and in the work tree.
        self.diff_quiet(&[boot.as_str(), head.as_str()]).await
            && self.diff_quiet(&[head.as_str()]).await
    }

    async fn package_json(&self, revision: &Commit) -> Option<Vec<u8>> {
        let object = format!("{}:package.json", revision.as_str());
        self.git(
            &[
                OsStr::new("cat-file"),
                OsStr::new("blob"),
                OsStr::new("--end-of-options"),
                OsStr::new(&object),
            ],
            PACKAGE_LIMIT,
        )
        .await
    }

    async fn restart_marker(&self) -> Option<String> {
        let program = [
            OsStr::new("stat"),
            OsStr::new("-c"),
            OsStr::new("%i:%y"),
            self.restart_marker.as_os_str(),
        ];
        String::from_utf8(self.run(&program, READ_LIMIT).await?).ok()
    }

    async fn lock_land(&self) -> Option<LandLock> {
        let directory = self.land_lock.parent()?;
        self.run(
            &[
                OsStr::new("mkdir"),
                OsStr::new("-p"),
                OsStr::new("--"),
                directory.as_os_str(),
            ],
            0,
        )
        .await?;

        // The lock path belongs to the agent: a process of its takes the
        // lock and holds it until the daemon closes its stdin, including if
        // the daemon dies.
        let mut holder = self
            .command(&[
                OsStr::new("flock"),
                OsStr::new("-n"),
                self.land_lock.as_os_str(),
                OsStr::new("sh"),
                OsStr::new("-c"),
                OsStr::new("echo locked; cat >/dev/null"),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let stdin = holder.stdin.take()?;
        let mut stdout = BufReader::new(holder.stdout.take()?);
        let mut reply = String::new();
        let locked = tokio::time::timeout(LAND_LOCK_TIME, stdout.read_line(&mut reply))
            .await
            .is_ok_and(|read| read.is_ok())
            && reply == "locked\n";
        if !locked {
            let mut stdin = stdin;
            let _ = stdin.shutdown().await;
            return None;
        }
        Some(LandLock {
            _holder: holder,
            _stdin: stdin,
        })
    }

    async fn scan_processes(&self, bundles: &Path, pids: &[u32]) -> Option<ProcessScan> {
        let pids: Vec<OsString> = pids.iter().map(|pid| pid.to_string().into()).collect();
        let mut program = vec![
            OsStr::new("timeout"),
            OsStr::new("20"),
            OsStr::new("bash"),
            OsStr::new("-c"),
            OsStr::new(PROCESS_SCAN),
            OsStr::new("bash"),
            OsStr::new("/proc"),
            bundles.as_os_str(),
        ];
        program.extend(pids.iter().map(OsString::as_os_str));
        ProcessScan::parse(&self.run(&program, SCAN_LIMIT).await?)
    }
}

/// The bundle bucket over HTTP: no redirects, bounded in size and time.
pub(crate) struct HttpBundles {
    client: reqwest::Client,
}

impl HttpBundles {
    fn new() -> Result<Self, rootcause::Report> {
        Ok(Self {
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(DOWNLOAD_TIME)
                .build()?,
        })
    }
}

impl BundleDownload for HttpBundles {
    async fn download(&self, url: &str, to: &Path) -> Result<(), DownloadError> {
        // reqwest's errors name the URL, whose query is a presigned
        // credential: only their kind is kept.
        let mut response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|_| DownloadError::Failed("the request failed"))?;
        if !response.status().is_success() {
            return Err(DownloadError::Failed("the bucket answered an error"));
        }
        if response
            .content_length()
            .is_some_and(|length| length > DOWNLOAD_LIMIT)
        {
            return Err(DownloadError::TooLarge);
        }
        let mut file = tokio::fs::File::create(to).await?;
        let mut written: u64 = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| DownloadError::Failed("the response was cut off"))?
        {
            written += chunk.len() as u64;
            if written > DOWNLOAD_LIMIT {
                return Err(DownloadError::TooLarge);
            }
            file.write_all(&chunk).await?;
        }
        file.sync_all().await?;
        Ok(())
    }
}
