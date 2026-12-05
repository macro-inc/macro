//! The daemon's state, root's and masked from the agent's sandbox:
//! `credential` (0600, `mgc_…`), `generation` (the enrollment generation it
//! was claimed for) and `deployment.json` (where to dial with it), in a 0700
//! directory on the data disk.

use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use hosted_runtimes::domain::enrollment::EnrollmentGeneration;
use hosted_runtimes::domain::ids::ComputerId;
use nom::Parser;
use nom::bytes::complete::{tag, take_while_m_n};
use nom::combinator::all_consuming;
use rootcause::prelude::ResultExt as _;
use serde::{Deserialize, Serialize};
use url::Url;
use zeroize::Zeroizing;

/// Where the image keeps it.
pub(crate) const DEFAULT_DIRECTORY: &str = "/home/.system/teammate-guest";
const CREDENTIAL: &str = "credential";
const GENERATION: &str = "generation";
const DEPLOYMENT: &str = "deployment.json";

/// Lowercase hex digits only.
pub(crate) fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// This computer's guest credential, `mgc_<12 hex>_<64 hex>`. Its `Debug`
/// redacts it, and it is wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Credential(Zeroizing<String>);

/// A credential of the wrong shape.
#[derive(Debug, thiserror::Error)]
#[error("a guest credential is mgc_<12 hex>_<64 hex>")]
pub(crate) struct InvalidCredential;

impl Credential {
    pub fn parse(value: &str) -> Result<Self, InvalidCredential> {
        let hex = |count| {
            take_while_m_n(count, count, |c: char| {
                c.is_ascii_digit() || ('a'..='f').contains(&c)
            })
        };
        all_consuming((tag("mgc_"), hex(12), tag("_"), hex(64)))
            .parse(value)
            .map(|_| Self(Zeroizing::new(value.to_owned())))
            .map_err(|_: nom::Err<nom::error::Error<&str>>| InvalidCredential)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential(**redacted**)")
    }
}

/// Where the stored credential dials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredDeployment {
    pub computer_id: ComputerId,
    pub agent_harness_url: Url,
    pub telemetry_url: Option<Url>,
}

/// A claimed credential and what it was claimed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stored {
    pub generation: EnrollmentGeneration,
    pub credential: Credential,
    pub deployment: StoredDeployment,
}

/// The state directory.
#[derive(Debug, Clone)]
pub(crate) struct StateDirectory(PathBuf);

impl StateDirectory {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    /// The stored credential, or `None` before the first claim. `generation`
    /// is written last, so a claim interrupted while storing reads as none.
    pub fn load(&self) -> Result<Option<Stored>, rootcause::Report> {
        let generation = match std::fs::read_to_string(self.0.join(GENERATION)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            generation => generation.context("could not read the stored generation")?,
        };
        let generation = EnrollmentGeneration::new(
            generation
                .trim()
                .parse()
                .context("the stored generation is not a number")?,
        );
        let credential = Zeroizing::new(
            std::fs::read_to_string(self.0.join(CREDENTIAL))
                .context("could not read the stored credential")?,
        );
        let credential = Credential::parse(credential.trim())?;
        let deployment = serde_json::from_slice(
            &std::fs::read(self.0.join(DEPLOYMENT))
                .context("could not read the stored deployment")?,
        )
        .context("the stored deployment is not valid JSON")?;
        Ok(Some(Stored {
            generation,
            credential,
            deployment,
        }))
    }

    /// Store a claimed credential, replacing an older one.
    pub fn store(&self, stored: &Stored) -> Result<(), rootcause::Report> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.0)
            .context("could not create the state directory")?;
        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700))
            .context("could not restrict the state directory")?;

        // Without a generation, the old credential stops counting before
        // the new one replaces it.
        match std::fs::remove_file(self.0.join(GENERATION)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            removed => removed.context("could not remove the stored generation")?,
        }
        write_private(
            &self.0.join(CREDENTIAL),
            format!("{}\n", stored.credential.expose()).as_bytes(),
        )?;
        write_private(
            &self.0.join(DEPLOYMENT),
            &serde_json::to_vec(&stored.deployment)?,
        )?;
        write_private(
            &self.0.join(GENERATION),
            format!("{}\n", stored.generation).as_bytes(),
        )?;
        Ok(())
    }
}

/// Write `contents` to `path` as root's 0600 file, replacing it whole.
fn write_private(path: &Path, contents: &[u8]) -> Result<(), rootcause::Report> {
    let staged = path.with_extension("staged");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&staged)
        .context(format!("could not write {}", staged.display()))?;
    // The mode applies only to a new file; a staged file left behind keeps its own.
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(contents)?;
    file.sync_all()?;
    std::fs::rename(&staged, path).context(format!("could not replace {}", path.display()))?;
    Ok(())
}
