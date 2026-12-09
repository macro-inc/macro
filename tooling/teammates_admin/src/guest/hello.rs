//! The guest's hello: what it is and what the computer runs.

use std::path::PathBuf;

use computer_types::EnrollmentGeneration;
use firecracker_host_api::GuestImage;
use teammate_guest_protocol::frame::{Build, Hello, HomeStatus, PROTOCOL_VERSION};

use super::agent_home::{AgentHomeConfig, home_status};
use super::commands::CAPABILITIES;

/// The image this boot runs, which `macro-restore` writes from MMDS.
const IMAGE_FILE: &str = "/run/macro/image";

/// The source revision of the image this boot runs (`macro.box.revision`):
/// the image's build writes it, so the daemon's package stays the same
/// across commits. Root's, like the rest of `/etc`.
const REVISION_FILE: &str = "/etc/macro/revision";

/// Where the hello's facts are read.
#[derive(Debug, Clone)]
pub(crate) struct Machine {
    pub image: PathBuf,
    /// The image's source revision ([`REVISION_FILE`]).
    pub revision: PathBuf,
    /// The agent's home (`--agent-home`), whose Home Manager status
    /// (`files/home-activate`, `files/home-rebuild`) is read as
    /// `home.rebuild` reads it: the agent can write it.
    pub home: AgentHomeConfig,
}

impl Machine {
    pub fn new(home: AgentHomeConfig) -> Self {
        Self {
            image: PathBuf::from(IMAGE_FILE),
            revision: PathBuf::from(REVISION_FILE),
            home,
        }
    }
}

impl Machine {
    /// The hello for a credential claimed for `generation`, with the
    /// selected `runtime`.
    pub fn hello(&self, generation: EnrollmentGeneration, runtime: Option<String>) -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            build: Build {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                commit: self.revision(),
            },
            capabilities: CAPABILITIES.to_vec().into(),
            image: self.image(),
            generation: u64::from(generation.get()),
            runtime,
            home: self.home(),
        }
    }

    /// The image's revision, or `unknown` when the image names none (a
    /// build outside the flake) or one that isn't a hex rev with an
    /// optional `-dirty`.
    fn revision(&self) -> String {
        use std::io::Read as _;

        let mut revision = String::new();
        let read = std::fs::File::open(&self.revision)
            .and_then(|file| file.take(128).read_to_string(&mut revision));
        let revision = revision.trim();
        let hex = revision.strip_suffix("-dirty").unwrap_or(revision);
        let valid =
            (7..=64).contains(&hex.len()) && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
        if read.is_ok() && valid {
            revision.to_owned()
        } else {
            "unknown".to_owned()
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
