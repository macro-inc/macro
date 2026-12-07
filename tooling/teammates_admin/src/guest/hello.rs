//! The guest's hello: what it is and what the computer runs.

use std::path::PathBuf;

use computer_types::EnrollmentGeneration;
use firecracker_host_api::GuestImage;
use teammate_guest_protocol::frame::{Build, Hello, HomeStatus, PROTOCOL_VERSION};

use super::agent_home::{AgentHomeConfig, home_status};
use super::commands::CAPABILITIES;

/// The image this boot runs, which `macro-restore` writes from MMDS.
const IMAGE_FILE: &str = "/run/macro/image";

/// The commit this daemon was built from. The image's nix build stamps it
/// (`nix/cloud-storage.nix`: the flake's rev, or its `-dirty` rev); a plain
/// `cargo build` has none, and says `unknown`.
const COMMIT: Option<&str> = option_env!("MACRO_SOURCE_COMMIT");

/// Where the hello's facts are read.
#[derive(Debug, Clone)]
pub(crate) struct Machine {
    pub image: PathBuf,
    /// The agent's home (`--agent-home`), whose Home Manager status
    /// (`files/home-activate`, `files/home-rebuild`) is read as
    /// `home.rebuild` reads it: the agent can write it.
    pub home: AgentHomeConfig,
}

impl Machine {
    pub fn new(home: AgentHomeConfig) -> Self {
        Self {
            image: PathBuf::from(IMAGE_FILE),
            home,
        }
    }
}

/// This daemon's build.
pub(crate) fn build() -> Build {
    Build {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        commit: COMMIT.unwrap_or("unknown").to_owned(),
    }
}

impl Machine {
    /// The hello for a credential claimed for `generation`, with the
    /// selected `runtime`.
    pub fn hello(&self, generation: EnrollmentGeneration, runtime: Option<String>) -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            build: build(),
            capabilities: CAPABILITIES.to_vec().into(),
            image: self.image(),
            generation: u64::from(generation.get()),
            runtime,
            home: self.home(),
        }
    }

    fn image(&self) -> Option<String> {
        let image = std::fs::read_to_string(&self.image).ok()?;
        GuestImage::try_new(image.trim()).ok().map(String::from)
    }

    /// No status yet (the agent's home was never activated) is no
    /// generation, as is one refused (a symlink, a FIFO) or unreadable.
    fn home(&self) -> HomeStatus {
        let status = match home_status(&self.home) {
            Ok(Some(status)) => status,
            Ok(None) => return HomeStatus::NoGeneration,
            Err(error) => {
                tracing::warn!(error = %error, "the teammate's Home Manager status could not be read");
                return HomeStatus::NoGeneration;
            }
        };
        match status.as_str() {
            "none" => HomeStatus::NoGeneration,
            "active" => HomeStatus::Active,
            "needs-switch" => HomeStatus::NeedsSwitch,
            "switch-failed" => HomeStatus::SwitchFailed,
            _ => {
                tracing::warn!("the teammate's Home Manager status is not one the guest knows");
                HomeStatus::NoGeneration
            }
        }
    }
}
