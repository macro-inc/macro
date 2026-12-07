//! What a computer reads at first boot to join Macro.
//!
//! The control plane hands one [`Enrollment`] as JSON to the Firecracker host,
//! which serves it to the guest through MMDS, or writes it into a file for
//! Docker computers, and deletes it once the computer connects.
//! These types are the contract between the control plane and
//! `macrod enroll` on a person's computer (macrod depends on this crate with
//! default features off) and the teammate guest daemon on an agent's, which
//! reads the fields it uses (`tooling/teammates_admin/src/guest/enrollment.rs`).

use crate::ids::{ComputerId, PairingId};

use crate::models::ComputerName;
use serde::{Deserialize, Serialize};

/// One-time join material: the computer, its deployment and what its daemon
/// claims a credential with ([`EnrollmentClaim`]). A copy read after that
/// claim is useless.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrollment {
    /// Computer this operation addresses.
    pub computer_id: ComputerId,
    /// Guest creation this one-time enrollment belongs to.
    pub generation: EnrollmentGeneration,
    /// Whom the computer is for (`role`), and what its daemon claims with.
    /// Never changes for a computer.
    #[serde(flatten)]
    pub claim: EnrollmentClaim,
    /// Display name the harness shows in Settings → Runtimes.
    pub name: ComputerName,
    /// The Macro deployment macrod joins, resolved when this enrollment was
    /// issued.
    pub deployment: Deployment,
    /// W3C context of the setup trace, so macrod's enrollment, claim and first
    /// reports join it. Opaque ids only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

impl Enrollment {
    /// Whom the computer is for. Decides the guest image and what the guest
    /// grants its user.
    pub fn role(&self) -> ComputerRole {
        match self.claim {
            EnrollmentClaim::Person { .. } => ComputerRole::Person,
            EnrollmentClaim::Agent { .. } => ComputerRole::Agent,
        }
    }

    /// The harness pairing a person's macrod claims; an agent's computer has
    /// none.
    pub fn pairing_id(&self) -> Option<PairingId> {
        match &self.claim {
            EnrollmentClaim::Person { pairing_id, .. } => Some(*pairing_id),
            EnrollmentClaim::Agent { .. } => None,
        }
    }
}

/// What a computer's daemon claims its credential with, by the computer's
/// role (`"role": "person"` or `"agent"` beside the enrollment's other
/// fields). Neither carries an agent's credentials: those arrive later in
/// the guest daemon's `agent.deliver`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum EnrollmentClaim {
    /// A person's computer: macrod claims a pre-approved harness pairing
    /// exactly once, for its harness credential.
    Person {
        /// One-time enrollment pairing.
        pairing_id: PairingId,
        /// Secret used to claim the pairing.
        #[serde(serialize_with = "serialize_device_secret")]
        device_secret: DeviceSecret,
    },
    /// An agent teammate's computer: the teammate guest daemon claims its
    /// computer credential (`POST /computers/{id}/guest/claim`). The harness
    /// keeps only the secret's hash, per generation.
    Agent {
        /// The one-time claim secret.
        #[serde(serialize_with = "serialize_guest_secret")]
        guest_secret: GuestSecret,
    },
}

/// The service addresses of the deployment a computer joins, as the guest
/// reaches them. Never persisted: each enrollment carries the current ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deployment {
    /// Which deployment this is: the computer's own spans carry it as
    /// `deployment.environment`, as the harness's do.
    pub environment: DeploymentEnvironment,
    /// agent_harness_service: macrod's runtime gateway and API.
    pub agent_harness_url: url::Url,
    /// document_storage_service: pairing claim and capability reports.
    pub document_storage_url: url::Url,
    /// The web app's origin, for links macrod prints.
    pub app_url: url::Url,
    /// Session egress: first-party MCP and the Anthropic gateway.
    pub egress_url: url::Url,
    /// OTLP/HTTP intake for the computer's own spans (macrod, the agent).
    /// Absent when the deployment has none the computer can reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_url: Option<url::Url>,
    /// Where teammate runtime bundles download from
    /// (`TeammateRuntimeBucketUrl`): the only origin the computer's runtime
    /// updater fetches from. Absent from enrollments issued before it was
    /// added; such a computer's updater keeps the deployed bucket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_bucket_url: Option<url::Url>,
}

/// The deployment could not be resolved; never carries a URL.
#[derive(Debug, thiserror::Error)]
#[error("the computer deployment addresses could not be resolved")]
pub struct DeploymentUnavailable;

/// Where the control plane reads the current deployment for an enrollment.
pub trait DeploymentSource: Send + Sync + 'static {
    /// The deployment as a computer reaches it now.
    fn deployment(&self) -> Result<Deployment, DeploymentUnavailable>;
}

pub use computer_types::{ComputerRole, DeploymentEnvironment, EnrollmentGeneration};

/// Issuing an enrollment failed; never carries the pairing secret.
#[derive(Debug, thiserror::Error)]
#[error("computer enrollment issuance failed")]
pub struct EnrollmentIssueError;

/// A pairing credential, exposed only explicitly and wiped when dropped.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct DeviceSecret(String);

impl DeviceSecret {
    /// Take ownership of a credential received from the harness registry.
    pub fn new(value: String) -> Self {
        Self(value)
    }
    /// Expose the credential for enrollment transport or pairing.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for DeviceSecret {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

impl std::fmt::Debug for DeviceSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeviceSecret(**redacted**)")
    }
}

impl std::fmt::Display for DeviceSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

fn serialize_device_secret<S: serde::Serializer>(
    secret: &DeviceSecret,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(secret.expose())
}

/// The length of a [`GuestSecret`] in bytes; it travels as twice as many hex
/// characters.
const GUEST_SECRET_BYTES: usize = 32;

/// The teammate guest daemon's one-time claim secret: 32 random bytes as 64
/// lowercase hex characters. Exposed only explicitly and wiped when dropped.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct GuestSecret(String);

/// A claim secret that is not 64 lowercase hex characters.
#[derive(Debug, thiserror::Error)]
#[error("a guest claim secret is 64 lowercase hex characters")]
pub struct InvalidGuestSecret;

impl GuestSecret {
    /// A fresh random secret.
    pub fn generate() -> Self {
        let mut bytes = zeroize::Zeroizing::new([0_u8; GUEST_SECRET_BYTES]);
        rand::RngCore::fill_bytes(&mut rand::rng(), bytes.as_mut_slice());
        Self(hex::encode(bytes.as_slice()))
    }

    /// Expose the secret for enrollment transport.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Its SHA-256, which is all the harness stores.
    pub fn hash(&self) -> [u8; 32] {
        crate::guest::sha256(&self.0)
    }
}

impl TryFrom<String> for GuestSecret {
    type Error = InvalidGuestSecret;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let secret = Self(value);
        if crate::guest::is_lower_hex(secret.expose(), GUEST_SECRET_BYTES * 2) {
            Ok(secret)
        } else {
            Err(InvalidGuestSecret)
        }
    }
}

impl Drop for GuestSecret {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

impl std::fmt::Debug for GuestSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuestSecret(**redacted**)")
    }
}

fn serialize_guest_secret<S: serde::Serializer>(
    secret: &GuestSecret,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(secret.expose())
}
