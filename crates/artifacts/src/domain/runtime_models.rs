//! What the runtime around a page needs from the server: the page's
//! credential, the viewer's consent and the viewer's rail pins.

use std::collections::BTreeSet;
use std::time::Duration;

use chrono::{DateTime, Utc};
use models_permissions::share_permission::access_level::AccessLevel;
use serde::Serialize;

/// How long a page's credential lasts. The frame renews it before then, so a
/// person removed from an artifact loses it within one lifetime.
pub const CREDENTIAL_LIFETIME: Duration = Duration::from_secs(5 * 60);

/// The most artifacts one person keeps on the rail.
pub const MAX_RAIL_PINS: usize = 12;

/// A viewer's level on an artifact, as the page sees it. "Can use" is the
/// stored Comment level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactViewerLevel)
)]
#[serde(rename_all = "snake_case")]
pub enum ViewerLevel {
    /// Can view: the page's requests are held to reads.
    View,
    /// Can use: the page may also change data as the viewer.
    Use,
    /// Can edit.
    Edit,
    /// Owner.
    Owner,
}

impl ViewerLevel {
    /// The level a document access level gives.
    pub fn from_access(level: AccessLevel) -> Self {
        match level {
            AccessLevel::View => Self::View,
            AccessLevel::Comment => Self::Use,
            AccessLevel::Edit => Self::Edit,
            AccessLevel::Owner => Self::Owner,
        }
    }

    /// The credential scope it gives: reads only at "Can view", changes too
    /// from "Can use" up.
    pub fn scope(self) -> CredentialScope {
        match self {
            Self::View => CredentialScope::View,
            Self::Use | Self::Edit | Self::Owner => CredentialScope::Use,
        }
    }

    /// Its name on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Use => "use",
            Self::Edit => "edit",
            Self::Owner => "owner",
        }
    }
}

/// The scope an artifact credential signs. Every SDK host holds a credential
/// to its scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactCredentialScope)
)]
#[serde(rename_all = "snake_case")]
pub enum CredentialScope {
    /// `artifact_view`: reads only.
    View,
    /// `artifact_use`: changes too, but nothing that reaches someone else and
    /// no permanent delete.
    Use,
}

impl CredentialScope {
    /// Its name on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Use => "use",
        }
    }
}

/// A signed credential, before the service adds what the frame needs with it.
pub struct IssuedCredential {
    /// The Macro API token. Never logged, never given to the page.
    pub token: String,
    /// When it stops being accepted.
    pub expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for IssuedCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedCredential")
            .field("token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A person's consent to an artifact's page acting as them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerConsent {
    /// When they agreed.
    pub granted_at: DateTime<Utc>,
    /// The connected apps they let the page use as them, by slug.
    pub apps: BTreeSet<String>,
}

/// What Macro's frame holds to run one person's requests from one page.
#[derive(Debug)]
pub struct PageCredential {
    /// The token and its expiry.
    pub credential: IssuedCredential,
    /// The scope it signs.
    pub scope: CredentialScope,
    /// The viewer's level, which the page reads to show controls as
    /// unavailable.
    pub level: ViewerLevel,
    /// The viewer's live consent, if they gave one.
    pub consent: Option<ViewerConsent>,
}

/// Whether a credential may be issued now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Go ahead.
    Admitted,
    /// Too many for this artifact and viewer; try again after this long.
    Limited {
        /// How long until the next one is allowed.
        retry_after: Duration,
    },
}

/// An artifact on a person's rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailPin {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// When it was pinned.
    pub pinned_at: DateTime<Utc>,
}
