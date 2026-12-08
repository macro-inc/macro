//! The internal request that issues an artifact page's credential.

use std::time::Duration;

use agent_attribution::scope::ArtifactScope;

/// The shortest credential lifetime. The frame renews the credential as needed.
pub const MIN_LIFETIME: Duration = Duration::from_secs(60);

/// The longest credential lifetime, limiting exposure after a leak or access removal.
pub const MAX_LIFETIME: Duration = Duration::from_secs(15 * 60);

/// Asks the authentication service for a credential for one person using
/// one artifact. The caller has already checked the person's level on the
/// artifact and names the scope it gives.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ArtifactCredentialRequest {
    /// The person using the page, as a Macro user id (`macro|…`).
    pub macro_user_id: String,
    /// The artifact's document id.
    pub artifact_id: uuid::Uuid,
    /// The scope the person's level on the artifact gives.
    pub scope: ArtifactScope,
    /// How long the credential lives, from [`MIN_LIFETIME`] to [`MAX_LIFETIME`].
    pub lifetime_seconds: u64,
}

/// The issued credential.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ArtifactCredentialResponse {
    /// A Macro API token for the person, signing the artifact and the scope.
    pub macro_api_token: String,
    /// When it stops being accepted, so the frame renews it before then.
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl std::fmt::Debug for ArtifactCredentialResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtifactCredentialResponse")
            .field("macro_api_token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}
