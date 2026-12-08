//! The enrollment as the guest daemon reads it: from MMDS v2, which only root
//! reaches on a Firecracker computer, or from a file on a Docker computer.
//!
//! It reads only the fields it uses from `hosted_runtimes`' `Enrollment`,
//! which the daemon's build can't depend on (it pulls sqlx and AWS).
//!
//! Beside its credential it records only the runtime bucket's origin, for
//! the runtime transaction ([`GuestEnrollment::record_bundle_origin`]). It
//! writes no `telemetry.env` as `macrod enroll` did: nothing on an agent
//! computer reads one, since the daemon exports to the intake its stored
//! deployment names and the agent reads its own from `agent.env`.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use computer_id::ComputerId;
use computer_types::{DeploymentEnvironment, EnrollmentGeneration};
use firecracker_host_api::mmds;
use nom::Parser;
use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{all_consuming, rest, verify};
use nom::sequence::preceded;
use rootcause::prelude::ResultExt;
use serde::Deserialize;
use url::Url;
use zeroize::Zeroizing;

use super::state::{StoredDeployment, is_lower_hex};

/// MMDS answers on the link; never wait long for it.
const MMDS_TIMEOUT: Duration = Duration::from_secs(2);
const MMDS_TOKEN_TTL_SECONDS: &str = "60";

/// Where the enrollment is (`--from`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnrollmentSource {
    /// MMDS v2 at its link-local address.
    Mmds,
    /// A JSON file; absent or empty until the host writes it.
    File(PathBuf),
}

/// `--from` is `mmds` or `file:<path>`.
#[derive(Debug, thiserror::Error)]
#[error("the enrollment source is `mmds` or `file:<path>`")]
pub(crate) struct InvalidEnrollmentSource;

impl FromStr for EnrollmentSource {
    type Err = InvalidEnrollmentSource;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mmds = all_consuming(tag("mmds")).map(|_| Self::Mmds);
        let file = preceded(tag("file:"), verify(rest, |path: &str| !path.is_empty()))
            .map(|path: &str| Self::File(PathBuf::from(path)));
        alt((mmds, file))
            .parse(value)
            .map(|(_, source)| source)
            .map_err(|_: nom::Err<nom::error::Error<&str>>| InvalidEnrollmentSource)
    }
}

/// The enrollment's one-time secret for the guest's claim: 64 lowercase hex
/// digits. Its `Debug` redacts it, and it is wiped when dropped.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct GuestSecret(Zeroizing<String>);

/// A guest secret of the wrong shape.
#[derive(Debug, thiserror::Error)]
#[error("a guest secret is 64 lowercase hex digits")]
pub(crate) struct InvalidGuestSecret;

impl TryFrom<String> for GuestSecret {
    type Error = InvalidGuestSecret;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let value = Zeroizing::new(value);
        if value.len() == 64 && is_lower_hex(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidGuestSecret)
        }
    }
}

impl GuestSecret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for GuestSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuestSecret(**redacted**)")
    }
}

/// The deployment fields the guest uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct GuestDeployment {
    /// Which deployment this is, for the daemon's spans.
    pub environment: DeploymentEnvironment,
    /// agent_harness_service: the claim and the socket.
    pub agent_harness_url: Url,
    /// OTLP/HTTP intake for the computer's own spans, when it has one.
    #[serde(default)]
    pub telemetry_url: Option<Url>,
    /// The only origin runtime bundles download from, when it names one.
    #[serde(default)]
    pub runtime_bucket_url: Option<Url>,
}

/// An enrollment the guest can claim with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GuestEnrollment {
    pub computer_id: ComputerId,
    pub generation: EnrollmentGeneration,
    pub secret: GuestSecret,
    pub deployment: GuestDeployment,
}

/// The enrollment's JSON, of which the guest reads these fields.
#[derive(Deserialize)]
struct EnrollmentFields {
    computer_id: ComputerId,
    generation: EnrollmentGeneration,
    /// Issued only to an agent teammate's computer.
    #[serde(default)]
    guest_secret: Option<GuestSecret>,
    deployment: GuestDeployment,
}

impl GuestEnrollment {
    /// The enrollment in `raw`, or `None` when it carries no guest secret
    /// (a person's computer's, which carries a harness pairing instead).
    pub fn parse(raw: &str) -> Result<Option<Self>, rootcause::Report> {
        let fields: EnrollmentFields = serde_json::from_str(raw)
            .map_err(|_| rootcause::report!("the enrollment is not valid enrollment JSON"))?;
        Ok(fields.guest_secret.map(|secret| Self {
            computer_id: fields.computer_id,
            generation: fields.generation,
            secret,
            deployment: fields.deployment,
        }))
    }

    /// Record the runtime bucket's origin at `path` (the transaction's
    /// `bundleOrigin`): one line without a trailing slash, world-readable
    /// (not a secret), or no file when the enrollment names none, so no
    /// bundle downloads. Written before the claimed credential is stored,
    /// so a daemon that dies between the two claims and writes it again.
    pub fn record_bundle_origin(&self, path: &Path) -> Result<(), rootcause::Report> {
        use std::os::unix::fs::PermissionsExt as _;

        let Some(url) = &self.deployment.runtime_bucket_url else {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(
                    rootcause::report!("could not remove {}: {error}", path.display()),
                ),
                _ => Ok(()),
            };
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .context(format!("could not create {}", parent.display()))?;
        }
        let staged = path.with_extension("guest-staged");
        std::fs::write(&staged, format!("{}\n", url.as_str().trim_end_matches('/')))
            .context(format!("could not write {}", staged.display()))?;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o644))
            .context(format!("could not set the mode of {}", staged.display()))?;
        std::fs::rename(&staged, path).context(format!("could not write {}", path.display()))?;
        Ok(())
    }

    /// What the state keeps of it beside the credential: the enrollment is
    /// removed from MMDS once the computer has connected, and the daemon
    /// still dials after a restart.
    pub fn stored_deployment(&self) -> StoredDeployment {
        StoredDeployment {
            computer_id: self.computer_id,
            environment: self.deployment.environment,
            agent_harness_url: self.deployment.agent_harness_url.clone(),
            telemetry_url: self.deployment.telemetry_url.clone(),
        }
    }
}

/// The MMDS client: never through a proxy, as MMDS is only reachable from
/// the microVM itself.
pub(crate) fn mmds_client() -> Result<reqwest::Client, rootcause::Report> {
    Ok(reqwest::Client::builder()
        .no_proxy()
        .timeout(MMDS_TIMEOUT)
        .build()?)
}

impl EnrollmentSource {
    /// The enrollment, or `None` when the source holds none or one without
    /// a guest secret. Its text is never recorded.
    pub async fn read(
        &self,
        mmds: &reqwest::Client,
    ) -> Result<Option<GuestEnrollment>, rootcause::Report> {
        let raw = match self {
            Self::File(path) => match tokio::fs::read_to_string(path).await {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                raw => Zeroizing::new(raw.context(format!(
                    "could not read the enrollment at {}",
                    path.display()
                ))?),
            },
            Self::Mmds => match read_mmds(mmds, mmds::ADDRESS).await? {
                Some(raw) => raw,
                None => return Ok(None),
            },
        };
        if raw.trim().is_empty() {
            return Ok(None);
        }
        GuestEnrollment::parse(&raw)
    }
}

/// MMDS v2: a session token, then the enrollment as JSON, or `None` for a
/// 404 (none issued, or removed once the computer connected).
#[tracing::instrument(name = "teammates.guest.read_mmds", skip_all, fields(found = tracing::field::Empty), err)]
async fn read_mmds(
    http: &reqwest::Client,
    address: &str,
) -> Result<Option<Zeroizing<String>>, rootcause::Report> {
    let token = http
        .put(format!("{address}{}", mmds::TOKEN_PATH))
        .header(mmds::TOKEN_TTL_HEADER, MMDS_TOKEN_TTL_SECONDS)
        .send()
        .await
        .context("could not reach MMDS")?
        .error_for_status()
        .context("MMDS refused a session token")?
        .text()
        .await
        .context("could not read the MMDS session token")?;
    let token = Zeroizing::new(token);

    let response = http
        .get(format!("{address}{}", mmds::ENROLLMENT_POINTER))
        .header(mmds::TOKEN_HEADER, token.as_str())
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .context("could not reach MMDS")?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        tracing::Span::current().record("found", false);
        return Ok(None);
    }
    let body = Zeroizing::new(
        response
            .text()
            .await
            .context("could not read the MMDS answer")?,
    );
    if !status.is_success() {
        rootcause::bail!("MMDS answered {status} for {}", mmds::ENROLLMENT_POINTER);
    }
    tracing::Span::current().record("found", true);
    Ok(Some(body))
}
