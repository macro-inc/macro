//! GitHub Actions runner labels.
//!
//! We run on Namespace (namespace.so) hosted runners, mostly selected by the
//! dashboard *profile* name — the same convention the deploy workflows already
//! use. Each
//! profile's persisted cache volume is configured in the Namespace dashboard;
//! that volume backs Cargo/Nix state while compiled objects use Namespace's
//! official remote sccache (see
//! [`crate::workflows::steps::mount_cache_volume`]).
//!
//! Release and deploy jobs add a [`JobPriority`] to their label so they start
//! ahead of PR CI when the workspace hits Namespace's concurrency limit.
//! `workflows::test` lists the workflows allowed one and checks that nothing
//! a pull request runs has one.

use std::fmt;

use gh_workflow::expr::typed::{Expr, Str};

#[cfg(test)]
mod test;

/// The in-VPC self-hosted runner with network access to RDS. Jobs here must not
/// build anything. Build on Namespace and pass the runner prebuilt tools.
pub const DB_MIGRATOR: &str = "db-migrator";

/// The GitHub-hosted larger runner that builds the Rust CI custom image. Its
/// CPU, RAM and disk stay at or below the smallest runner size that should be
/// allowed to use the image.
pub const RUST_CI_IMAGE_GENERATION: &str = "linux-rust-ci-image-generation-small";

/// GitHub's hosted Linux image, for a job that must still run when Namespace
/// or the in-VPC runner gives the deploys none. It has Node, `jq` and `curl`.
pub const GITHUB_LINUX: &str = "ubuntu-latest";

/// The GitHub-hosted Windows Server 2025 runner that launches the desktop app.
/// [`Runner::Windows`] runs jobs elevated in non-interactive session 0, where
/// WebView2 cannot start.
pub const GITHUB_WINDOWS: &str = "windows-2025";

/// A Namespace runner profile. The set of profiles we're allowed to target is
/// closed; `Display` renders the `runs-on` label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runner {
    /// Tiny profile for lightweight automation that does not need cache volume.
    TinyNoCache,
    /// Small profile for light jobs (path filtering).
    Small,
    /// Mid-size profile, shared with the deploy workflows. Its *default* cache
    /// volume is churned by deploys, so always pair it with
    /// [`Runner::with_cache_tag`] to give a workload its own volume.
    Mid,
    /// Dedicated CI profile for the heavy compile + test jobs. Has its own
    /// cache volume, isolated from the deploy profiles so deploy's churn can't
    /// evict the CI Cargo/Nix caches.
    RustCi,
    /// 32 vCPU, 64 GiB profile for the Rust `test` and `check` jobs, which are
    /// held back by compile parallelism and memory on smaller runners.
    Large,
    /// Apple Silicon, for jobs that need a real Apple SDK. A machine label
    /// rather than a dashboard profile, so it needs no setup outside this file.
    MacOsArm,
    /// Larger Apple Silicon machine for desktop release builds.
    MacOsArmLarge,
    /// Apple Silicon on Namespace's macOS Tahoe "slim" image, for iOS builds:
    /// it installs Xcode 27.1 and the iOS 27.1 SDK beside newer Xcodes, which
    /// the Sequoia image lacks. Pair it with
    /// [`crate::workflows::steps::select_ios_xcode`], since the image's
    /// default Xcode moves with each release.
    MacOsTahoeArm,
    /// Windows Server on x86_64, for jobs that need the MSVC toolchain. A
    /// machine label like [`Runner::MacOsArm`].
    Windows,
}

impl fmt::Display for Runner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Runner::TinyNoCache => "namespace-profile-linux-tiny-no-cache",
            Runner::Small => "namespace-profile-linux-small",
            Runner::Mid => "namespace-profile-linux-mid",
            Runner::RustCi => "namespace-profile-linux-rust-ci",
            Runner::Large => "namespace-profile-linux-large-build",
            Runner::MacOsArm => "nscloud-macos-sequoia-arm64-6x14",
            Runner::MacOsArmLarge => "nscloud-macos-sequoia-arm64-12x28",
            Runner::MacOsTahoeArm => "nscloud-macos-tahoe-slim-arm64-6x14",
            Runner::Windows => "nscloud-windows-2022-amd64-8x16",
        })
    }
}

impl Runner {
    /// Render the `runs-on` label with an explicit cache *tag*
    /// (`<profile>;overrides.cache-tag=<tag>`), for a volume apart from the
    /// profile's default one.
    ///
    /// Every job on a tag forks the newest generation its node holds, and the
    /// last job to finish cleanly on that node replaces it, with no merge. Keep
    /// jobs that read back what they wrote apart from jobs that would overwrite
    /// it. A new tag starts empty, so its first jobs fetch the whole Nix store.
    /// Compiled objects use the separately named remote sccache.
    pub fn with_cache_tag(self, tag: &str) -> RunnerLabel {
        RunnerLabel::new(self).with_cache_tag(tag)
    }

    /// Render the `runs-on` label with a Namespace job priority; see
    /// [`RunnerLabel::with_priority`].
    pub fn with_priority(self, priority: JobPriority) -> RunnerLabel {
        RunnerLabel::new(self).with_priority(priority)
    }

    /// Render the `runs-on` label with the job priority of the environment a
    /// deploy targets; see [`RunnerLabel::with_environment_priority`].
    pub fn with_environment_priority(self, environment: Expr<Str>) -> RunnerLabel {
        RunnerLabel::new(self).with_environment_priority(environment)
    }
}

/// Which waiting jobs Namespace starts first while the workspace is at its
/// concurrency limit: the lowest `job.priority` first, and any job with a
/// priority before every job without one. Below the limit every job starts
/// at once and priority does nothing.
///
/// PR CI and scheduled checks take no priority, so a deploy never waits
/// behind a queue of pull request runs. Namespace documents no range; the
/// gaps leave room for tiers in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobPriority {
    /// Production releases and deploys, and the release builds they ship.
    Production,
    /// Deploys to dev: after production, before PR CI.
    Dev,
}

impl JobPriority {
    /// The number Namespace orders by; lower starts first.
    pub const fn value(self) -> u8 {
        match self {
            JobPriority::Production => 10,
            JobPriority::Dev => 50,
        }
    }

    /// [`JobPriority::Production`] when `environment` is `prod`, otherwise
    /// [`JobPriority::Dev`], as the expression a reusable or dispatched deploy
    /// sets from its `environment` input or matrix leg.
    pub fn for_environment(environment: Expr<Str>) -> Expr<Str> {
        environment.eq("prod").then_else(
            JobPriority::Production.value().to_string(),
            JobPriority::Dev.value().to_string(),
        )
    }
}

/// The value after `job.priority=`: a fixed tier, or an expression GitHub
/// resolves before it queues the job, which is what Namespace then sees.
#[derive(Debug, Clone)]
enum PrioritySetting {
    Fixed(JobPriority),
    ForEnvironment(Expr<Str>),
}

impl fmt::Display for PrioritySetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrioritySetting::Fixed(priority) => write!(f, "{}", priority.value()),
            PrioritySetting::ForEnvironment(environment) => {
                write!(f, "{}", JobPriority::for_environment(environment.clone()))
            }
        }
    }
}

/// A `runs-on` label: a [`Runner`] plus the Namespace settings appended to it
/// as `;key=value` pairs. Namespace takes `job.priority` inline on both
/// profiles and machine labels, unlike settings that machine labels take
/// through a separate `namespace-features:` label.
#[derive(Debug, Clone)]
pub struct RunnerLabel {
    runner: Runner,
    cache_tag: Option<String>,
    priority: Option<PrioritySetting>,
}

impl RunnerLabel {
    fn new(runner: Runner) -> Self {
        Self {
            runner,
            cache_tag: None,
            priority: None,
        }
    }

    /// Use the cache volume `tag`; see [`Runner::with_cache_tag`].
    pub fn with_cache_tag(mut self, tag: &str) -> Self {
        self.cache_tag = Some(tag.to_owned());
        self
    }

    /// Start this job ahead of lower-priority and unprioritized jobs while
    /// Namespace is at its concurrency limit.
    pub fn with_priority(mut self, priority: JobPriority) -> Self {
        self.priority = Some(PrioritySetting::Fixed(priority));
        self
    }

    /// Like [`RunnerLabel::with_priority`], with the tier
    /// [`JobPriority::for_environment`] picks for `environment`.
    pub fn with_environment_priority(mut self, environment: Expr<Str>) -> Self {
        self.priority = Some(PrioritySetting::ForEnvironment(environment));
        self
    }
}

impl fmt::Display for RunnerLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.runner)?;
        if let Some(tag) = &self.cache_tag {
            write!(f, ";overrides.cache-tag={tag}")?;
        }
        if let Some(priority) = &self.priority {
            write!(f, ";job.priority={priority}")?;
        }
        Ok(())
    }
}

impl From<RunnerLabel> for serde_json::Value {
    fn from(label: RunnerLabel) -> Self {
        Self::String(label.to_string())
    }
}
