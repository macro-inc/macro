//! The agent as the transaction sees it: its ids, the boundaries it is
//! reached through ([`AgentService`], [`AgentView`], [`BundleDownload`]),
//! and what its files say.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

use crate::guest::state::is_lower_hex;

/// A git commit id, 40 lowercase hex digits: a runtime bundle's version
/// (the commit it was built from), or a revision of the agent's brain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Commit(String);

impl Commit {
    pub fn parse(value: &str) -> Option<Self> {
        (value.len() == 40 && is_lower_hex(value)).then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A systemd invocation id, 32 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Invocation(String);

impl Invocation {
    pub fn parse(value: &str) -> Option<Self> {
        (value.len() == 32 && is_lower_hex(value)).then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the agent's `HEAD` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reference {
    /// A branch, `refs/heads/…`, not yet checked by git.
    Branch(String),
    /// A detached commit.
    Commit(Commit),
}

/// The agent's service, through systemd.
pub(crate) trait AgentService: Send + Sync + 'static {
    /// The running invocation, or `None` when the service isn't active.
    fn invocation(&self) -> impl Future<Output = Option<Invocation>> + Send;

    /// Whether the service is anything but stopped (`inactive` or
    /// `failed`): active, starting, stopping, or waiting to restart.
    fn running(&self) -> impl Future<Output = bool> + Send;

    /// Restart the service; whether systemd did, within its limit.
    fn restart(&self) -> impl Future<Output = bool> + Send;
}

/// The agent's files and checkout, read as the agent in its sandbox.
pub(crate) trait AgentView: Send + Sync + 'static {
    /// Held while the agent can't land or commit; released when dropped.
    type LandLock: Send;

    /// A small regular file the agent can write (not a symlink, at most
    /// 4 KiB), or `None`.
    fn read(&self, file: &Path) -> impl Future<Output = Option<String>> + Send;

    /// The commit `reference` names in the agent's checkout.
    fn resolve(&self, reference: &Reference) -> impl Future<Output = Option<Commit>> + Send;

    /// Whether `head`, and the checkout's work tree, behave as `boot` did:
    /// no difference outside the brain's persisted `state`.
    fn behavior_matches(&self, boot: &Commit, head: &Commit) -> impl Future<Output = bool> + Send;

    /// `package.json` at `revision`.
    fn package_json(&self, revision: &Commit) -> impl Future<Output = Option<Vec<u8>>> + Send;

    /// The agent's restart marker's identity (inode and mtime), or `None`
    /// without one.
    fn restart_marker(&self) -> impl Future<Output = Option<String>> + Send;

    /// Take the agent's land lock, or `None` while a land or commit holds it.
    fn lock_land(&self) -> impl Future<Output = Option<Self::LandLock>> + Send;

    /// Which bundles under `bundles` the agent's processes `pids` run from,
    /// read as the agent (its own processes' `/proc` entries need no
    /// capability), or `None` if the scan failed.
    fn scan_processes(
        &self,
        bundles: &Path,
        pids: &[u32],
    ) -> impl Future<Output = Option<ProcessScan>> + Send;
}

/// What a scan of the agent's processes saw.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ProcessScan {
    /// The bundles a process's executable, working directory or a file it
    /// maps is in.
    pub bundles: HashSet<Commit>,
    /// Processes it saw but couldn't read (a non-dumpable one refuses).
    pub unreadable: Vec<u32>,
    /// Processes it didn't see: exited, or hidden from the agent.
    pub missing: Vec<u32>,
}

impl ProcessScan {
    /// The scan's output: one `used <bundle>`, `unreadable <pid>` or
    /// `missing <pid>` per line. Anything else fails it. A used name that
    /// isn't a bundle version is no bundle.
    pub fn parse(output: &[u8]) -> Option<Self> {
        let mut scan = Self::default();
        for line in std::str::from_utf8(output).ok()?.lines() {
            match line.split_once(' ')? {
                ("used", name) => scan.bundles.extend(Commit::parse(name)),
                ("unreadable", pid) => scan.unreadable.push(pid.parse().ok()?),
                ("missing", pid) => scan.missing.push(pid.parse().ok()?),
                _ => return None,
            }
        }
        Some(scan)
    }
}

/// The scan [`AgentView::scan_processes`] runs as the agent, in bash:
/// `<proc> <bundles> <pid>...`. Each process's paths are as it sees them,
/// and the agent binds the bundles at their own path, so they are compared
/// as strings: the scan's own unit doesn't bind the bundles.
pub(crate) const PROCESS_SCAN: &str = r#"proc=$1 bundles=$2
shift 2
declare -A used=()
note() {
  case $1 in
    "$bundles"/?*)
      local rest=${1#"$bundles"/}
      [ -n "${rest%%/*}" ] && used[${rest%%/*}]=1
      ;;
  esac
}
for pid in "$@"; do
  process=$proc/$pid
  if exe=$(readlink -- "$process/exe") && cwd=$(readlink -- "$process/cwd") && maps=$(cat -- "$process/maps"); then
    note "$exe"
    note "$cwd"
    while IFS= read -r line; do
      case $line in
        */*)
          path=/${line#*/}
          note "${path% (deleted)}"
          ;;
      esac
    done <<<"$maps"
  elif [ -e "$process" ]; then
    echo "unreadable $pid"
  else
    echo "missing $pid"
  fi
done
for name in "${!used[@]}"; do
  echo "used $name"
done
"#;

/// Where a bundle downloads from.
pub(crate) trait BundleDownload: Send + Sync + 'static {
    /// Download `url` (already checked against the bundle origin) to `to`.
    fn download(
        &self,
        url: &str,
        to: &Path,
    ) -> impl Future<Output = Result<(), DownloadError>> + Send;
}

/// A download that didn't finish. Never carries the presigned URL.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DownloadError {
    #[error("the bundle download failed: {0}")]
    Failed(&'static str),
    #[error("the bundle is larger than its limit")]
    TooLarge,
    #[error("the bundle could not be written: {0}")]
    Io(#[from] std::io::Error),
}

/// The agent's readiness receipt (`packages/muppet/host/maintenance.ts`).
#[derive(Deserialize)]
pub(super) struct ReadyReceipt {
    pub invocation: String,
    pub runtime: String,
    pub head: String,
}

/// The agent's drain receipt, written once it is fenced and idle.
#[derive(Deserialize)]
pub(super) struct DrainReceipt {
    pub invocation: String,
    pub token: String,
}

/// A file's contents without trailing newlines, as a shell's `$(…)` reads them.
pub(super) fn trimmed(text: &str) -> &str {
    text.trim_end_matches('\n')
}

/// `ref: refs/heads/<name>` or a commit id, as `HEAD` holds them.
pub(super) fn parse_head(head: &str) -> Option<Reference> {
    use nom::Parser;
    use nom::branch::alt;
    use nom::bytes::complete::{tag, take_while1};
    use nom::combinator::{all_consuming, map_opt, recognize, rest};
    use nom::sequence::preceded;

    let name = take_while1(|c: char| !c.is_whitespace());
    let branch = preceded(tag("ref: "), recognize((tag("refs/heads/"), name)))
        .map(|name: &str| Reference::Branch(name.to_owned()));
    let commit = map_opt(rest, |id: &str| Commit::parse(id).map(Reference::Commit));
    let parsed: nom::IResult<&str, Reference> = all_consuming(alt((branch, commit))).parse(head);
    parsed.ok().map(|(_, reference)| reference)
}

/// Whether behavior with this `package.json` runs on a runtime with this
/// `template.json` and muppet `package.json`: it asks for no newer muppet
/// API than the runtime has, and its dependency fields are the template's.
pub(super) fn compatible_package(
    behavior: &serde_json::Value,
    template: &serde_json::Value,
    muppet: &serde_json::Value,
) -> bool {
    const KEYS: [&str; 6] = [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
        "workspaces",
        "overrides",
    ];
    // A JSON number that is a whole number a JavaScript integer can hold.
    fn level(value: &serde_json::Value) -> Option<f64> {
        let number = value.as_f64()?;
        let whole = number.floor() == number && (0.0..=9_007_199_254_740_991.0).contains(&number);
        whole.then_some(number)
    }

    let (Some(behavior), Some(template), Some(muppet)) = (
        behavior.as_object(),
        template.as_object(),
        muppet.as_object(),
    ) else {
        return false;
    };
    let need = match behavior.get("muppetApi") {
        Some(need) => level(need),
        None => Some(0.0),
    };
    let has = muppet.get("apiLevel").and_then(level);
    let (Some(need), Some(has)) = (need, has) else {
        return false;
    };
    let null = serde_json::Value::Null;
    need <= has
        && KEYS
            .iter()
            .all(|key| behavior.get(*key).unwrap_or(&null) == template.get(*key).unwrap_or(&null))
}
