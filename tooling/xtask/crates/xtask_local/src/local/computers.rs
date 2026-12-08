//! Macro computers on a local stack: which fleet `agent_harness_service`'s
//! computer control plane drives, the `COMPUTERS_*` env it reads, and the
//! macro-box image the Docker fleet runs.
//!
//! - `docker`: computers are privileged `macro-box` containers on this
//!   machine's daemon, joined to the instance's `services` network so macrod
//!   dials the stack in-network. The harness already mounts the Docker socket
//!   for local sandboxes; it also gets the enrollment directory at the same
//!   absolute path, because the daemon resolves the bind sources it creates.
//! - `off` (the default): no attached fleet; emits no `COMPUTERS_*` settings
//!   and builds no macro-box image.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::{Deserialize, Serialize};

use super::instance::{Instance, Port};
use super::stage::Stage;
use super::{Mode, repo_root};

#[cfg(test)]
mod test;

/// Tag the `.#macro-box-docker` image stream loads as.
pub const DOCKER_IMAGE: &str = "macro-box:latest";
/// Tag the `.#macro-box-agent-docker` image stream loads as: the agent-mode guest
/// agent teammates' computers run.
pub const DOCKER_AGENT_IMAGE: &str = "macro-box-agent:latest";
pub const DOCKER_HOST_NAME: &str = "local-docker";
/// Label `hosted_runtimes_outbound::docker_fleet` puts on every computer.
pub const COMPUTER_ID_LABEL: &str = "macro.computer_id";

/// The `OVERRIDE_*` service URLs macrod's enrollment needs.
const MACROD_SERVICES: &[&str] = &[
    "OVERRIDE_API_GATEWAY_URL",
    "OVERRIDE_AGENT_HARNESS_EGRESS_URL",
    "OVERRIDE_AGENT_HARNESS_SERVICE_URL",
    "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL",
    "OVERRIDE_AUTH_SERVICE_URL",
    "OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL",
    "OVERRIDE_SCHEDULED_ACTION_SERVICE_URL",
    "OVERRIDE_CONNECTION_GATEWAY_URL",
    "OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL",
    "OVERRIDE_MCP_SERVICE_URL",
    // Agent teammates clone and push their workspace repo here; the harness
    // builds clone URLs from this same override.
    "OVERRIDE_AGENT_GIT_SERVICE_URL",
    "OVERRIDE_APP_SERVICE_URL",
];

/// Which fleet runs a stack's Macro computers.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fleet {
    /// Containers on this machine's Docker daemon.
    Docker,
    /// No computer control plane.
    Off,
}

#[derive(Args, Clone, Default)]
pub struct ComputersArgs {
    /// Which fleet runs Macro computers. Defaults to `off`: `docker` builds
    /// the two macro-box images with Nix before the stack starts.
    #[arg(long, value_enum)]
    pub computers: Option<Fleet>,
    /// Run no computer control plane (the default; `--computers off`).
    #[arg(long, conflicts_with = "computers")]
    pub no_computers: bool,
}

impl ComputersArgs {
    /// The chosen fleet: `off` unless `--computers` names one.
    pub fn fleet(&self) -> Fleet {
        if self.no_computers {
            Fleet::Off
        } else {
            self.computers.unwrap_or(Fleet::Off)
        }
    }
}

/// One instance's computers setup.
#[derive(Clone, Debug)]
pub struct Computers {
    fleet: Fleet,
    /// Whether this mode can run computers at all (`run_dev` can't).
    local_infra: bool,
    instance: Instance,
}

impl Computers {
    /// Computers run on fully local stacks only: `run_dev` points at shared
    /// dev resources, and the control plane's URL overrides are local-only.
    pub fn new(mode: Mode, fleet: Fleet, instance: &Instance) -> Self {
        let local_infra = mode.spec().runs_local_infra;
        let fleet = if local_infra { fleet } else { Fleet::Off };
        Self {
            fleet,
            local_infra,
            instance: instance.clone(),
        }
    }

    pub fn fleet(&self) -> Fleet {
        self.fleet
    }

    pub fn instance(&self) -> &Instance {
        &self.instance
    }

    /// Host directory holding each Docker computer's enrollment.
    pub fn enrollment_dir(&self) -> PathBuf {
        self.instance
            .artifact_dir()
            .join("computers")
            .join("enrollments")
    }

    /// Replace every `COMPUTERS_*` key with this fleet's. `env` must already
    /// hold the stack's in-network service URLs (`LocalEnv::to_env`).
    pub fn write_env(&self, env: &mut BTreeMap<String, String>) -> Result<()> {
        let computers = match self.fleet {
            Fleet::Off => BTreeMap::new(),
            Fleet::Docker => self.docker_env(env)?,
        };
        env.retain(|key, _| !key.starts_with("COMPUTERS_"));
        env.extend(computers);
        Ok(())
    }

    fn docker_env(&self, env: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>> {
        let overrides = MACROD_SERVICES
            .iter()
            .map(|name| {
                let gateway = format!("http://proxy:{}", self.instance.port(Port::ComputerGateway));
                let url = if *name == "OVERRIDE_API_GATEWAY_URL" {
                    gateway
                } else if *name == "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL" {
                    // Through the gateway, as hosted: its `/dss` routes send the
                    // live event streams (macrod's trigger stream) to
                    // event_stream_service and the rest to the storage service.
                    format!("{gateway}/dss")
                } else {
                    in_network(env, name)?
                };
                Ok((name.to_string(), url))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mut settings = BTreeMap::from([
            ("COMPUTERS_FLEET".into(), "docker".into()),
            (
                "COMPUTERS_CONTROL_PLANE_ID".into(),
                format!("local-{}", self.instance.name()),
            ),
            ("COMPUTERS_HOST_NAME".into(), DOCKER_HOST_NAME.into()),
            ("COMPUTERS_IMAGE".into(), DOCKER_IMAGE.into()),
            ("COMPUTERS_AGENT_IMAGE".into(), DOCKER_AGENT_IMAGE.into()),
            ("COMPUTERS_DOCKER_MEMORY_GB".into(), "32".into()),
            (
                "COMPUTERS_DOCKER_NETWORK".into(),
                self.instance.network_services(),
            ),
            (
                "COMPUTERS_DOCKER_ENROLLMENT_DIR".into(),
                self.enrollment_dir().display().to_string(),
            ),
        ]);
        settings.extend(overrides);
        Ok(settings)
    }

    /// Build and load the macro-box images for the Docker fleet. Nix is the
    /// build cache; the load is skipped while the daemon holds an image tagged
    /// with the build's store hash.
    pub fn ensure_image(&self, stage: &Stage, no_build: bool) -> Result<()> {
        if self.fleet != Fleet::Docker {
            return Ok(());
        }
        if no_build {
            stage.note(&format!(
                "computer images: skipping build (--no-build); using {DOCKER_IMAGE} and {DOCKER_AGENT_IMAGE}"
            ));
            return Ok(());
        }
        if stage.is_dry_run() {
            for build in &GUEST_BUILDS {
                stage.note(&format!(
                    "computer image: would `nix build .#{}` and load {}",
                    build.attribute, build.tag
                ));
            }
            return Ok(());
        }
        // The images build beside the rest of the bring-up, in their own quiet lane: two lanes
        // can't share the spinner. One `nix build` for both: they share the
        // evaluation and the guest packages, which two builds would each wait
        // for.
        let stage = stage.background(super::telemetry::COMPUTERS_LANE);
        let mut built = Vec::new();
        stage.run_step("Building the computer images with Nix", || {
            built = nix_build_images(&GUEST_BUILDS)?;
            Ok(())
        })?;
        for (build, store_path) in GUEST_BUILDS.iter().zip(built) {
            load_image(&stage, build, store_path)?;
        }
        Ok(())
    }

    /// What the developer must know once the stack is up.
    pub fn print_hint(&self, stage: &Stage) {
        match self.fleet {
            Fleet::Off if self.local_infra => stage.note(
                "  computers: off (pass --computers docker to buy and run Macro computers locally)",
            ),
            Fleet::Off => {}
            Fleet::Docker => stage.note(&format!(
                "  computers: Docker fleet `{DOCKER_HOST_NAME}` ({DOCKER_IMAGE}) on {}",
                self.instance.network_services()
            )),
        }
    }
}

fn in_network(env: &BTreeMap<String, String>, name: &str) -> Result<String> {
    env.get(name)
        .cloned()
        .with_context(|| format!("computers need {name}, which the local env does not set"))
}

/// A guest image the Docker fleet runs: the flake output that streams it, the
/// repository and tag it loads as.
struct GuestBuild {
    attribute: &'static str,
    repository: &'static str,
    tag: &'static str,
}

const REGULAR_BUILD: GuestBuild = GuestBuild {
    attribute: "macro-box-docker",
    repository: "macro-box",
    tag: DOCKER_IMAGE,
};

const AGENT_BUILD: GuestBuild = GuestBuild {
    attribute: "macro-box-agent-docker",
    repository: "macro-box-agent",
    tag: DOCKER_AGENT_IMAGE,
};

const GUEST_BUILDS: [GuestBuild; 2] = [REGULAR_BUILD, AGENT_BUILD];

/// Prefix of the tags naming the build an image was loaded from.
const BUILD_TAG_PREFIX: &str = "nix-";

/// `<repository>:nix-<store hash>`: the tag a load from `store_path` gets.
/// The daemon is shared, so every worktree on the machine sees it.
fn build_tag(repository: &str, store_path: &str) -> Result<String> {
    let hash = Path::new(store_path)
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split_once('-'))
        .map(|(hash, _)| hash)
        .filter(|hash| !hash.is_empty())
        .with_context(|| format!("{store_path} is not a Nix store path"))?;
    Ok(format!("{repository}:{BUILD_TAG_PREFIX}{hash}"))
}

/// Point `build.tag` at the image streamed from `store_path`, loading it only
/// when no worktree on this machine has loaded that build yet.
///
/// A load tags `build.tag`, and only then is the build tag copied from it, so
/// two worktrees loading at once could copy each other's image: the whole
/// check, load and tag runs under one lock every worktree shares.
fn load_image(stage: &Stage, build: &GuestBuild, store_path: String) -> Result<()> {
    let _lock = lock_image_loads(stage)?;
    let loaded = build_tag(build.repository, &store_path)?;
    if image_id(&loaded)?.is_some() {
        return docker_tag(&loaded, build.tag);
    }
    stage.run_step(&format!("Loading {} into Docker", build.tag), || {
        stream_into_docker(&store_path)?;
        docker_tag(build.tag, &loaded)?;
        remove_older_build_tags(build.repository, &loaded);
        Ok(())
    })
}

/// The images' store paths, in `builds` order, built if they aren't yet.
fn nix_build_images(builds: &[GuestBuild]) -> Result<Vec<String>> {
    let attributes: Vec<String> = builds
        .iter()
        .map(|build| format!(".#{}", build.attribute))
        .collect();
    let output = Command::new("nix")
        .args(["build", "--no-link", "--print-out-paths"])
        .args(&attributes)
        .current_dir(repo_root())
        .output()
        .with_context(|| format!("running nix build {}", attributes.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(20).collect();
        bail!(
            "nix build {} failed (pass --no-computers to skip computers):\n{}",
            attributes.join(" "),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    built_store_paths(&String::from_utf8_lossy(&output.stdout), builds.len())
}

/// `nix build --print-out-paths` prints one path per installable, in order.
fn built_store_paths(stdout: &str, expected: usize) -> Result<Vec<String>> {
    let paths: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if paths.len() != expected {
        bail!(
            "nix build printed {} output paths, expected {expected}:\n{stdout}",
            paths.len()
        );
    }
    Ok(paths)
}

/// Machine-wide lock on computer image loads (the Docker daemon is shared),
/// held until the returned file drops.
fn lock_image_loads(stage: &Stage) -> Result<File> {
    let home = macro_env_var::maybe_read_env("HOME").context("HOME is not set")?;
    let dir = PathBuf::from(home).join(".local/state/macro-local");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(IMAGE_LOAD_LOCK_FILE);
    let file = File::create(&path).with_context(|| format!("creating {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => return Ok(file),
        Err(TryLockError::WouldBlock) => {
            stage.note("another worktree is loading a computer image; waiting for it");
        }
        Err(TryLockError::Error(error)) => {
            return Err(error).with_context(|| format!("locking {}", path.display()));
        }
    }
    file.lock()
        .with_context(|| format!("locking {}", path.display()))?;
    Ok(file)
}

const IMAGE_LOAD_LOCK_FILE: &str = "computer-image-load.lock";

/// Run the `streamLayeredImage` script at `store_path` into `docker load`: the
/// image is never written out as a tarball.
fn stream_into_docker(store_path: &str) -> Result<()> {
    let mut stream = Command::new(store_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {store_path}"))?;
    let image = stream
        .stdout
        .take()
        .context("the image stream has no stdout")?;
    // The stream logs every layer to stderr; drain it so it never blocks.
    let mut stream_stderr = stream
        .stderr
        .take()
        .context("the image stream has no stderr")?;
    let stderr_reader = std::thread::spawn(move || {
        let mut log = String::new();
        let _ = stream_stderr.read_to_string(&mut log);
        log
    });
    let load = Command::new("docker")
        .args(["load", "--quiet"])
        .stdin(image)
        .output()
        .context("running docker load")?;
    let status = stream
        .wait()
        .with_context(|| format!("waiting for {store_path}"))?;
    let log = stderr_reader
        .join()
        .map_err(|_| anyhow::anyhow!("reading the image stream's log panicked"))?;
    // A failed load closes the pipe and fails the stream too; report the load.
    if !load.status.success() {
        bail!(
            "docker load from {store_path} failed: {}",
            String::from_utf8_lossy(&load.stderr).trim()
        );
    }
    if !status.success() {
        let tail: Vec<&str> = log.lines().rev().take(20).collect();
        bail!(
            "{store_path} failed:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    Ok(())
}

fn docker_tag(source: &str, target: &str) -> Result<()> {
    let output = Command::new("docker")
        .args(["tag", source, target])
        .output()
        .context("running docker tag")?;
    if !output.status.success() {
        bail!(
            "docker tag {source} {target} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Untag the builds loaded before `current`, so the daemon keeps one build per
/// repository. Best effort: an image a container still runs keeps its layers.
fn remove_older_build_tags(repository: &str, current: &str) {
    let Ok(listed) = Command::new("docker")
        .args([
            "image",
            "ls",
            repository,
            "--format",
            "{{.Repository}}:{{.Tag}}",
        ])
        .output()
    else {
        return;
    };
    let older: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .map(str::trim)
        .filter(|tag| is_older_build_tag(repository, current, tag))
        .map(str::to_owned)
        .collect();
    if older.is_empty() {
        return;
    }
    let _ = Command::new("docker").arg("rmi").args(&older).output();
}

fn is_older_build_tag(repository: &str, current: &str, tag: &str) -> bool {
    tag != current
        && tag
            .strip_prefix(repository)
            .and_then(|rest| rest.strip_prefix(':'))
            .is_some_and(|rest| rest.starts_with(BUILD_TAG_PREFIX))
}

/// The daemon's id for `tag`, `None` when it has none.
fn image_id(tag: &str) -> Result<Option<String>> {
    let output = Command::new("docker")
        .args(["image", "inspect", "--format", "{{.Id}}", tag])
        .output()
        .context("running docker image inspect")?;
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()))
}

/// Remove this instance's Docker computers and their data volumes: a fresh
/// stack has no rows for them, and they would hold its `services` network open.
pub fn remove_containers(instance: &Instance) {
    let Ok(listed) = Command::new("docker")
        .args(["ps", "--all", "--quiet"])
        .args(["--filter", &format!("label={COMPUTER_ID_LABEL}")])
        .args([
            "--filter",
            &format!("network={}", instance.network_services()),
        ])
        .output()
    else {
        return;
    };
    let ids: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if ids.is_empty() {
        return;
    }
    let _ = Command::new("docker")
        .args(["rm", "--force", "--volumes"])
        .args(&ids)
        .output();
    remove_volumes(instance);
}

/// The data volumes DockerFleet labels with this instance's control plane.
fn remove_volumes(instance: &Instance) {
    let Ok(listed) = Command::new("docker")
        .args(["volume", "ls", "--quiet"])
        .args([
            "--filter",
            &format!("label=macro.control_plane=local-{}", instance.name()),
        ])
        .output()
    else {
        return;
    };
    let volumes: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if volumes.is_empty() {
        return;
    }
    let _ = Command::new("docker")
        .args(["volume", "rm", "--force"])
        .args(&volumes)
        .output();
}
