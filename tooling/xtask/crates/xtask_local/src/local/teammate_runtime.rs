//! The worktree's teammate runtime, released into the stack's LocalStack so
//! the harness's release rollout installs it on running teammate computers,
//! as dev and prod install a `main` release. A TypeScript-only change to
//! `packages/teammate`, `packages/muppet` or `packages/observability` then
//! needs no new agent image.
//!
//! [`build`] runs beside the computer image build: it builds
//! `.#macro-agent-runtime`'s halves, lays them over each other and fills
//! their transpiler cache as the derivation does, and packs them with the release workflows' own
//! `agent_runtime_pack.sh` into the instance's artifact dir. [`publish`]
//! runs once LocalStack and the database are up: it writes the bucket
//! layout the `Teammate runtime release` workflow writes on `main`
//! (`agent-runtime-bundles/<source>/{runtime.tar.zst,manifest.json}`,
//! `contracts/<major>.json`, `releases/<version>.json`) and makes sure a
//! default release channel follows the newest release.
//!
//! A local release's `sourceSha` is no commit: it is the first 40 hex digits
//! of the bundle's SHA-256, so a dirty worktree has one, the same bytes always
//! get the same one, and the guest (which stages a bundle under it) never
//! sees two archives under one name. Its version follows the workflow's
//! numbering: the same archive as the newest release of the package's
//! major.minor is that release again (a rerun publishes nothing), anything
//! else is the next patch, so the newest publish is the newest release.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use semver::Version;
use serde::{Deserialize, Serialize};

use super::computers::{Computers, Fleet};
use super::instance::{Instance, Port};
use super::resources::TEAMMATE_RUNTIME_BUCKET;
use super::stage::Stage;
use super::{passwords_vault, repo_root};

#[cfg(test)]
mod test;

/// The flake output both release workflows build.
const RUNTIME_ATTRIBUTE: &str = ".#macro-agent-runtime";
/// The bundle format, shared with the release workflows.
const PACK_SCRIPT: &str =
    include_str!("../../../xtask_workflows/src/workflows/scripts/agent_runtime_pack.sh");
/// Fills a laid-out runtime's `transpiler-cache`, as `.#macro-agent-runtime`
/// does.
const PREWARM_SCRIPT: &str =
    include_str!("../../../../../../nix/macro-box/files/agent-runtime-prewarm");
/// Where the bundles, contracts and release records live in the bucket.
const BUNDLES: &str = "agent-runtime-bundles";
/// The default channel a fresh stack gets, following the newest release.
const LOCAL_CHANNEL: &str = "local";
/// The bundle's archive, in the staging dir and in the bucket.
const ARCHIVE: &str = "runtime.tar.zst";
const MANIFEST: &str = "manifest.json";
/// What the build knew besides the manifest.
const BUILD: &str = "build.json";
const RECORD: &str = "release.json";
/// The out-links of the runtime's two halves: GC roots while they are
/// laid over each other and packed.
const OUT_LINK: &str = "halves";
/// The runtime laid out from its halves, kept between runs so a TypeScript
/// edit replaces only the sources.
const TREE: &str = "tree";

/// What [`build`] leaves for [`publish`] beside the archive and manifest.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Built {
    /// The halves' store paths, to skip packing them again.
    halves: Halves,
    /// The `.#macro-agent-runtime` derivation, as a release records it.
    drv_path: String,
    template_contract: String,
}

/// `.#macro-agent-runtime`'s `base` (packages and SDK) and `sources` (the
/// TypeScript, lockfile and template), which it lays over each other, and
/// the agent's Bun, which fills its transpiler cache.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Halves {
    base: String,
    sources: String,
    bun: String,
}

/// The manifest fields a release is numbered by.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: String,
    digest: String,
    teammate_version: String,
}

/// The release record fields a rerun compares.
#[derive(Debug, Deserialize)]
struct Record {
    digest: String,
}

/// The staging dir of `instance`'s runtime bundle.
fn staging_dir(instance: &Instance) -> PathBuf {
    instance
        .artifact_dir()
        .join("computers")
        .join("teammate-runtime")
}

/// Build and pack the worktree's teammate runtime for a Docker fleet. Nix
/// builds the runtime's halves (a TypeScript edit rebuilds only the small
/// `sources`); they are laid over each other here rather than through the
/// store, which would copy and hash every package on each edit. An
/// unchanged runtime is not packed again.
pub fn build(stage: &Stage, computers: &Computers, no_build: bool) -> Result<()> {
    if computers.fleet() != Fleet::Docker {
        return Ok(());
    }
    if no_build {
        stage.note("teammate runtime: skipping build (--no-build); publishing the last one");
        return Ok(());
    }
    if stage.is_dry_run() {
        stage.note(&format!(
            "teammate runtime: would build {RUNTIME_ATTRIBUTE}'s base and sources, pack and publish them"
        ));
        return Ok(());
    }
    let stage = stage.background(super::telemetry::COMPUTERS_LANE);
    let dir = staging_dir(computers.instance());
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut built = None;
    stage.run_step("Building the teammate runtime with Nix", || {
        built = Some(nix_build(&dir)?);
        Ok(())
    })?;
    let (halves, drv_path) = built.context("the teammate runtime build returned nothing")?;
    if read_built(&dir).is_some_and(|previous| previous.halves == halves)
        && dir.join(ARCHIVE).is_file()
        && dir.join(MANIFEST).is_file()
    {
        return Ok(());
    }
    stage.run_step("Packing the teammate runtime bundle", || {
        pack(&dir, halves, drv_path)
    })
}

/// Instantiate `.#macro-agent-runtime` and build its halves, linked from
/// `dir`: the halves and the runtime's derivation, which a release records.
fn nix_build(dir: &Path) -> Result<(Halves, String)> {
    let derivations: Derivations = serde_json::from_str(&nix(&[
        "eval",
        "--json",
        RUNTIME_ATTRIBUTE,
        "--apply",
        "runtime: { runtime = runtime.drvPath; base = runtime.base.drvPath; \
         sources = runtime.sources.drvPath; bun = runtime.agentBun.drvPath; }",
    ])?)
    .context("reading the runtime's derivations")?;
    let out_link = dir.join(OUT_LINK).display().to_string();
    let base = format!("{}^out", derivations.base);
    let sources = format!("{}^out", derivations.sources);
    let bun = format!("{}^out", derivations.bun);
    let printed = nix(&[
        "build",
        "--json",
        "--out-link",
        &out_link,
        &base,
        &sources,
        &bun,
    ])?;
    let [base, sources, bun] = built_outputs(&printed)?;
    Ok((Halves { base, sources, bun }, derivations.runtime))
}

/// The derivations [`nix_build`] evaluates.
#[derive(Debug, Deserialize)]
struct Derivations {
    runtime: String,
    base: String,
    sources: String,
    bun: String,
}

/// Run `nix` with `args` at the repository root; its stdout.
fn nix(args: &[&str]) -> Result<String> {
    let output = Command::new("nix")
        .args(args)
        .current_dir(repo_root())
        .output()
        .with_context(|| format!("running nix {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "nix {} failed (pass --no-computers to skip computers):\n{}",
            args[0],
            tail(&String::from_utf8_lossy(&output.stderr))
        );
    }
    String::from_utf8(output.stdout).context("reading nix's output")
}

/// The `N` outputs `nix build --json` printed, in order.
fn built_outputs<const N: usize>(stdout: &str) -> Result<[String; N]> {
    #[derive(Deserialize)]
    struct NixBuilt {
        outputs: Outputs,
    }
    #[derive(Deserialize)]
    struct Outputs {
        out: String,
    }
    let built: Vec<NixBuilt> =
        serde_json::from_str(stdout).with_context(|| format!("reading nix build's {stdout}"))?;
    let printed = built.len();
    <[String; N]>::try_from(
        built
            .into_iter()
            .map(|built| built.outputs.out)
            .collect::<Vec<_>>(),
    )
    .map_err(|_| anyhow::anyhow!("nix build printed {printed} results, expected {N}"))
}

fn read_built(dir: &Path) -> Option<Built> {
    serde_json::from_slice(&std::fs::read(dir.join(BUILD)).ok()?).ok()
}

/// Lay `sources` over a copy of `base` in `$3` (as the runtime derivation
/// does), copying `base` only when it changed: each path in `sources` that
/// `base` lacks replaces its old copy. Every directory ends read-only, as in
/// the store, so the archive's modes match the derivation's.
const ASSEMBLE: &str = r#"base=$1 sources=$2 tree=$3
if [[ ! -d $tree || $(cat "$tree.base" 2>/dev/null) != "$base" ]]; then
  rm -f "$tree.base"
  if [[ -e $tree ]]; then chmod -R u+w "$tree" && rm -rf "$tree"; fi
  cp -a "$base" "$tree"
  printf '%s' "$base" >"$tree.base"
fi
while IFS= read -r -d '' path; do
  relative=${path#"$sources"/}
  parent=.
  [[ $relative != */* ]] || parent=${relative%/*}
  [[ -d $base/$parent && ! -e $base/$relative ]] || continue
  chmod u+w "$tree/$parent"
  if [[ -e $tree/$relative ]]; then chmod -R u+w "$tree/$relative" && rm -rf "$tree/$relative"; fi
  cp -a "$path" "$tree/$relative"
  chmod a-w "$tree/$parent"
done < <(find "$sources" -mindepth 1 -print0)
"#;

/// Fill the tree's transpiler cache afresh with the agent's Bun (`$5`), as
/// the runtime derivation does after laying out its halves, and leave it
/// read-only as in the store. The start it loads prints to stdout, which
/// carries the template contract, so its output goes to stderr.
const FILL_CACHE: &str = r#"chmod u+w "$tree"
if [[ -e $tree/transpiler-cache ]]; then
  chmod -R u+w "$tree/transpiler-cache" && rm -rf "$tree/transpiler-cache"
fi
prewarm "$5/bin/bun" "$tree" >&2
chmod -R a-w "$tree/transpiler-cache"
chmod a-w "$tree"
"#;

/// Lay the halves out in `dir` and pack them with the workflows' format; the
/// source is the archive's digest (see the module docs).
fn pack(dir: &Path, halves: Halves, drv_path: String) -> Result<()> {
    for stale in [BUILD, ARCHIVE, MANIFEST, "runtime.tar"] {
        let _ = std::fs::remove_file(dir.join(stale));
    }
    let tree = dir.join(TREE).display().to_string();
    let contract = run_pack_script(
        &format!(
            r#"{ASSEMBLE}
{FILL_CACHE}
pack_runtime_bundle "$tree" "$4"
rm -f "$4/runtime.tar"
write_runtime_manifest "$tree" "${{digest:0:40}}" "$4/manifest.json"
runtime_template_contract"#
        ),
        &[
            &halves.base,
            &halves.sources,
            &tree,
            &dir.display().to_string(),
            &halves.bun,
        ],
    )?;
    let built = Built {
        halves,
        drv_path,
        template_contract: contract.trim().to_owned(),
    };
    std::fs::write(dir.join(BUILD), serde_json::to_vec(&built)?)
        .with_context(|| format!("writing {}", dir.join(BUILD).display()))
}

/// Run `script` after the pack functions, with zstd and jq from the flake's
/// nixpkgs (as the workflows resolve them), at the repository root. Returns
/// its stdout.
fn run_pack_script(script: &str, args: &[&str]) -> Result<String> {
    let full = format!(
        "set -euo pipefail\ntool() {{ \"$@\"; }}\nprewarm() (\n{PREWARM_SCRIPT}\n)\n{PACK_SCRIPT}\n{script}\n"
    );
    let output = Command::new("nix")
        .args([
            "shell",
            "--inputs-from",
            ".",
            "nixpkgs#zstd",
            "nixpkgs#jq",
            "-c",
            "bash",
            "-c",
            &full,
            "agent_runtime_pack",
        ])
        .args(args)
        .current_dir(repo_root())
        .output()
        .context("running the runtime pack script")?;
    if !output.status.success() {
        bail!(
            "the runtime pack script failed:\n{}",
            tail(&String::from_utf8_lossy(&output.stderr))
        );
    }
    String::from_utf8(output.stdout).context("reading the pack script's output")
}

fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().rev().take(20).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

/// Release the last [`build`] into the stack's LocalStack and make sure a
/// default channel follows the newest release. Needs LocalStack provisioned
/// and the database migrated.
pub fn publish(stage: &Stage, computers: &Computers) -> Result<()> {
    if computers.fleet() != Fleet::Docker || stage.is_dry_run() {
        return Ok(());
    }
    let instance = computers.instance();
    let dir = staging_dir(instance);
    let (Some(built), Ok(manifest)) = (read_built(&dir), read_manifest(&dir)) else {
        stage.note("teammate runtime: nothing built yet; teammates run their image's runtime");
        return Ok(());
    };
    let mut released = None;
    stage.run_step("Publishing the teammate runtime release", || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("building tokio runtime")?;
        released = Some(runtime.block_on(publish_async(instance, &dir, &built, &manifest))?);
        Ok(())
    })?;
    let Some((version, new)) = released else {
        return Ok(());
    };
    let channel = ensure_channel(instance, version.major)?;
    stage.note(&format!(
        "teammate runtime: {} {version} (source {}); {channel}",
        if new {
            "released"
        } else {
            "already released as"
        },
        manifest.version
    ));
    Ok(())
}

fn read_manifest(dir: &Path) -> Result<Manifest> {
    let path = dir.join(MANIFEST);
    serde_json::from_slice(&std::fs::read(&path)?)
        .with_context(|| format!("reading {}", path.display()))
}

/// The bucket keys of one bundle and its release.
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    archive: String,
    manifest: String,
    contract: String,
    release: String,
}

impl Layout {
    fn new(source: &str, version: &Version) -> Self {
        Self {
            archive: format!("{BUNDLES}/{source}/{ARCHIVE}"),
            manifest: format!("{BUNDLES}/{source}/{MANIFEST}"),
            contract: format!("{BUNDLES}/contracts/{}.json", version.major),
            release: release_key(version),
        }
    }
}

fn release_key(version: &Version) -> String {
    format!("{BUNDLES}/releases/{version}.json")
}

/// What to publish for an archive.
#[derive(Debug, PartialEq, Eq)]
enum Release {
    /// It is already the newest release of its major.minor.
    Existing(Version),
    /// It is released as this version.
    New(Version),
}

/// The versions among release record keys, skipping any that name none.
fn released_versions<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<Version> {
    keys.into_iter()
        .filter_map(|key| {
            key.strip_prefix(&format!("{BUNDLES}/releases/"))?
                .strip_suffix(".json")
        })
        .filter_map(|name| Version::parse(name).ok())
        .filter(|version| version.pre.is_empty() && version.build.is_empty())
        .collect()
}

/// The newest release of `package`'s major.minor.
fn newest_of_minor(package: &Version, released: &[Version]) -> Option<Version> {
    released
        .iter()
        .filter(|version| version.major == package.major && version.minor == package.minor)
        .max()
        .cloned()
}

/// The workflow's numbering: the newest release again when it is this
/// archive, else the next patch, or `package` for the first of its
/// major.minor. `newest` is that release and its digest.
fn next_release(package: &Version, newest: Option<(&Version, &str)>, digest: &str) -> Release {
    match newest {
        Some((version, released)) if released == digest => Release::Existing(version.clone()),
        Some((version, _)) => Release::New(Version::new(
            version.major,
            version.minor,
            version.patch + 1,
        )),
        None => Release::New(Version::new(package.major, package.minor, package.patch)),
    }
}

/// The version the bundle is released as, and whether this call released it.
async fn publish_async(
    instance: &Instance,
    dir: &Path,
    built: &Built,
    manifest: &Manifest,
) -> Result<(Version, bool)> {
    let package = Version::parse(&manifest.teammate_version).with_context(|| {
        format!(
            "the runtime's teammate version {}",
            manifest.teammate_version
        )
    })?;
    let url = format!("http://localhost:{}/", instance.port(Port::LocalStack));
    let config = macro_aws_config::local_aws_config(&url).await;
    let s3 = aws_sdk_s3::Client::from_conf(
        aws_sdk_s3::config::Builder::from(&config)
            .force_path_style(true)
            .build(),
    );
    let keys = list_keys(&s3, &format!("{BUNDLES}/releases/")).await?;
    let newest = newest_of_minor(
        &package,
        &released_versions(keys.iter().map(String::as_str)),
    );
    let newest_digest = match &newest {
        Some(version) => {
            let bytes = get(&s3, &release_key(version))
                .await?
                .with_context(|| format!("release {version} is listed but can't be read"))?;
            let record: Record = serde_json::from_slice(&bytes)
                .with_context(|| format!("reading release {version}"))?;
            Some(record.digest)
        }
        None => None,
    };
    let version = match next_release(
        &package,
        newest.as_ref().zip(newest_digest.as_deref()),
        &manifest.digest,
    ) {
        Release::Existing(version) => return Ok((version, false)),
        Release::New(version) => version,
    };
    let layout = Layout::new(&manifest.version, &version);
    run_pack_script(
        r#"write_release_record "$1/manifest.json" "$2" "$3" "$4" "$5" "$1/release.json""#,
        &[
            &dir.display().to_string(),
            &version.to_string(),
            &version.major.to_string(),
            &built.drv_path,
            &built.template_contract,
        ],
    )?;
    // The release last: the harness never reads a release without its bundle.
    put_once(&s3, &layout.archive, &dir.join(ARCHIVE)).await?;
    put_once(&s3, &layout.manifest, &dir.join(MANIFEST)).await?;
    let contract = serde_json::to_vec(&serde_json::json!({
        "major": version.major,
        "templateContract": built.template_contract,
    }))?;
    put_bytes_once(&s3, &layout.contract, contract).await?;
    put_once(&s3, &layout.release, &dir.join(RECORD)).await?;
    Ok((version, true))
}

async fn list_keys(s3: &aws_sdk_s3::Client, prefix: &str) -> Result<Vec<String>> {
    let mut pages = s3
        .list_objects_v2()
        .bucket(TEAMMATE_RUNTIME_BUCKET)
        .prefix(prefix)
        .into_paginator()
        .send();
    let mut keys = Vec::new();
    while let Some(page) = pages.next().await {
        let page = page.with_context(|| format!("listing {TEAMMATE_RUNTIME_BUCKET}/{prefix}"))?;
        keys.extend(
            page.contents()
                .iter()
                .filter_map(|o| o.key())
                .map(str::to_owned),
        );
    }
    Ok(keys)
}

async fn get(s3: &aws_sdk_s3::Client, key: &str) -> Result<Option<Vec<u8>>> {
    match s3
        .get_object()
        .bucket(TEAMMATE_RUNTIME_BUCKET)
        .key(key)
        .send()
        .await
    {
        Ok(object) => {
            let bytes = object
                .body
                .collect()
                .await
                .with_context(|| format!("reading {key}"))?;
            Ok(Some(bytes.into_bytes().to_vec()))
        }
        Err(error) if error.as_service_error().is_some_and(|e| e.is_no_such_key()) => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {key}")),
    }
}

async fn exists(s3: &aws_sdk_s3::Client, key: &str) -> Result<bool> {
    match s3
        .head_object()
        .bucket(TEAMMATE_RUNTIME_BUCKET)
        .key(key)
        .send()
        .await
    {
        Ok(_) => Ok(true),
        Err(error) if error.as_service_error().is_some_and(|e| e.is_not_found()) => Ok(false),
        Err(error) => Err(error).with_context(|| format!("checking {key}")),
    }
}

/// Create `key` from `path` unless it exists. Every key is immutable, as in
/// the release bucket: an archive's and manifest's keys are named by the
/// archive's digest, so one that exists holds these bytes.
async fn put_once(s3: &aws_sdk_s3::Client, key: &str, path: &Path) -> Result<()> {
    if exists(s3, key).await? {
        return Ok(());
    }
    let body = aws_sdk_s3::primitives::ByteStream::from_path(path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    s3.put_object()
        .bucket(TEAMMATE_RUNTIME_BUCKET)
        .key(key)
        .body(body)
        .send()
        .await
        .with_context(|| format!("publishing {key}"))?;
    Ok(())
}

/// Create `key` holding `bytes` unless it exists. A major's contract is
/// pinned by its first release; a later one that differs means the template
/// changed without a major bump, which the PR check refuses.
async fn put_bytes_once(s3: &aws_sdk_s3::Client, key: &str, bytes: Vec<u8>) -> Result<()> {
    if exists(s3, key).await? {
        return Ok(());
    }
    s3.put_object()
        .bucket(TEAMMATE_RUNTIME_BUCKET)
        .key(key)
        .body(bytes.into())
        .send()
        .await
        .with_context(|| format!("publishing {key}"))?;
    Ok(())
}

/// Make the default channel follow the newest release of `major` when the
/// stack has no default channel yet, as a fresh one has none. A default
/// channel someone set up is left alone. Describes the default channel.
fn ensure_channel(instance: &Instance, major: u64) -> Result<String> {
    let output = passwords_vault::container_output(
        instance,
        "postgres",
        &[
            "psql",
            "-U",
            "user",
            "-d",
            "macrodb",
            "-v",
            "ON_ERROR_STOP=1",
            "-qtAc",
            &channel_sql(major),
        ],
    )
    .context("seeding the local release channel")?;
    Ok(describe_channel(output.trim(), major))
}

/// Insert the local default channel unless there is a default, then read the
/// default as `name|major|follow_newest|paused`. Postgres renders a boolean
/// concatenated into text as `true` or `false`.
fn channel_sql(major: u64) -> String {
    format!(
        "INSERT INTO release_channel (channel, major, follow_newest, is_default) \
         SELECT '{LOCAL_CHANNEL}', {major}, true, true \
         WHERE NOT EXISTS (SELECT 1 FROM release_channel WHERE is_default) \
         ON CONFLICT DO NOTHING; \
         SELECT channel || '|' || major || '|' || follow_newest || '|' || (paused_at IS NOT NULL) \
         FROM release_channel WHERE is_default"
    )
}

/// What the developer should know about the default channel, from
/// [`channel_sql`]'s row.
fn describe_channel(row: &str, major: u64) -> String {
    let fields: Vec<&str> = row.lines().last().unwrap_or_default().split('|').collect();
    let [name, channel_major, follow, paused] = fields[..] else {
        return "WARNING: no default release channel; running teammates keep their runtime"
            .to_owned();
    };
    if channel_major != major.to_string() {
        return format!(
            "WARNING: default channel `{name}` tracks major {channel_major}, not {major}; \
             running teammates keep their runtime"
        );
    }
    if paused == "true" {
        return format!(
            "WARNING: default channel `{name}` is paused; unpause it to roll this release"
        );
    }
    if follow != "true" {
        return format!("default channel `{name}` does not follow the newest release; promote it");
    }
    format!("default channel `{name}` rolls it to running teammates")
}
