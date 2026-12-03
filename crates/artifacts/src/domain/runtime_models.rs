//! What the runtime around a page needs from the server: the page's
//! credential, the viewer's consent, and the viewer's rail pins and Home
//! widgets.

use std::time::Duration;

use chrono::{DateTime, Utc};
use models_permissions::share_permission::access_level::AccessLevel;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::domain::error::ArtifactError;
use crate::domain::manifest::{MAX_PROPS, is_prop_name, is_scene_id};

/// How long a page's credential lasts. The frame renews it before then, so a
/// person removed from an artifact loses it within one lifetime.
pub const CREDENTIAL_LIFETIME: Duration = Duration::from_secs(5 * 60);

/// The most artifacts one person keeps on the rail.
pub const MAX_RAIL_PINS: usize = 12;

/// The most artifacts one person shows on Home. Each runs its page live, and
/// every artifact's origin loads the runtime on its own.
pub const MAX_HOME_WIDGETS: usize = 6;

/// The most widgets one person keeps stored, shown or not: a widget whose
/// access ended stays stored and comes back with access, and every stored one
/// is within what the list reads, so it can be found to remove.
pub const MAX_STORED_HOME_WIDGETS: u8 = 32;

/// The tallest saved height of a widget, in pixels. Home fits a widget to a
/// lower cap; this only bounds what is stored.
pub const MAX_WIDGET_HEIGHT: u32 = 4096;

/// The longest text property a widget passes its page, in characters.
pub const MAX_WIDGET_PROP_CHARS: usize = 2000;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewerConsent {
    /// When they agreed.
    pub granted_at: DateTime<Utc>,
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

/// What a Home widget shows: the settings a document embed keeps
/// (`block-artifact/core/embed-settings.ts`). Props are checked for shape
/// here; the app keeps only those the version it shows declares, of their
/// declared type, as for an embed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WidgetSettings {
    scene: Option<String>,
    props: Map<String, Value>,
    height: Option<u32>,
}

impl WidgetSettings {
    /// Settings from what the person chose: a scene id (`None` is the main
    /// page), props of name to string, number or boolean, and the page's
    /// last measured height in pixels.
    pub fn new(
        scene: Option<String>,
        props: Map<String, Value>,
        height: Option<u32>,
    ) -> Result<Self, ArtifactError> {
        if let Some(scene) = &scene
            && !is_scene_id(scene)
        {
            return Err(ArtifactError::InvalidRequest(format!(
                "scene {scene:?} is not a scene id"
            )));
        }

        if props.len() > MAX_PROPS {
            return Err(ArtifactError::InvalidRequest(format!(
                "a widget sets at most {MAX_PROPS} properties"
            )));
        }
        for (name, value) in &props {
            if !is_prop_name(name) {
                return Err(ArtifactError::InvalidRequest(format!(
                    "property name {name:?} must be 1 to 64 letters, digits or `_`"
                )));
            }
            let value_ok = match value {
                Value::String(text) => text.chars().count() <= MAX_WIDGET_PROP_CHARS,
                Value::Number(_) | Value::Bool(_) => true,
                Value::Null | Value::Array(_) | Value::Object(_) => false,
            };
            if !value_ok {
                return Err(ArtifactError::InvalidRequest(format!(
                    "property {name:?} must be a number, a boolean or text of at most {MAX_WIDGET_PROP_CHARS} characters"
                )));
            }
        }

        if let Some(height) = height
            && !(1..=MAX_WIDGET_HEIGHT).contains(&height)
        {
            return Err(ArtifactError::InvalidRequest(format!(
                "a widget's height is 1 to {MAX_WIDGET_HEIGHT} pixels"
            )));
        }

        Ok(Self {
            scene,
            props,
            height,
        })
    }

    /// The scene it shows; `None` is the main page.
    pub fn scene(&self) -> Option<&str> {
        self.scene.as_deref()
    }

    /// The props it passes the page, by name.
    pub fn props(&self) -> &Map<String, Value> {
        &self.props
    }

    /// The page's last measured height in pixels, if measured.
    pub fn height(&self) -> Option<u32> {
        self.height
    }
}

/// An artifact on a person's Home.
#[derive(Debug, Clone, PartialEq)]
pub struct HomeWidget {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// Its owner.
    pub owner_id: String,
    /// What it shows.
    pub settings: WidgetSettings,
    /// When it was added.
    pub added_at: DateTime<Utc>,
}
