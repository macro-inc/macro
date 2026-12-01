//! Private link values and errors.

mod app_path;
#[cfg(test)]
mod test;

pub use app_path::AppPath;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use rand::{Rng, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Characters in a generated token: about 131 bits of randomness.
const TOKEN_LENGTH: usize = 22;

/// The opaque handle in a private link's URL (`/app/l/<token>`). It names an
/// item without saying what it is; only a viewer with access learns that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateLinkToken(String);

impl PrivateLinkToken {
    /// A fresh random token.
    pub fn generate() -> Self {
        let token = rand::rng()
            .sample_iter(Alphanumeric)
            .take(TOKEN_LENGTH)
            .map(char::from)
            .collect();
        Self(token)
    }

    /// The token as written in the URL.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for PrivateLinkToken {
    type Err = PrivateLinkError;

    /// Accepts only the shape [`Self::generate`] makes, so anything else is
    /// refused before a database read.
    fn from_str(token: &str) -> Result<Self, Self::Err> {
        let has_shape =
            token.len() == TOKEN_LENGTH && token.chars().all(|c| c.is_ascii_alphanumeric());
        if !has_shape {
            return Err(PrivateLinkError::NotFound);
        }
        Ok(Self(token.to_owned()))
    }
}

/// What a private link points at: the item whose access decides who may open
/// it, and the in-app path that shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateLinkTarget {
    /// Kind of the item whose access is checked.
    pub entity_type: EntityType,
    /// Id of the item whose access is checked.
    pub entity_id: String,
    /// Where the app opens it.
    pub path: AppPath,
}

/// A link to store, or the existing one for the same target.
#[derive(Clone, Debug)]
pub struct NewPrivateLink {
    /// Used when no link for the target exists yet.
    pub token: PrivateLinkToken,
    /// What the link points at.
    pub target: PrivateLinkTarget,
    /// Who made it.
    pub created_by: MacroUserIdStr<'static>,
}

/// Request to make a private link.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePrivateLink {
    /// Kind of the item, whose access decides who may open the link.
    // Inlined so it doesn't claim the shared `EntityType` component name.
    #[schema(inline)]
    pub entity_type: EntityType,
    /// Id of the item.
    pub entity_id: String,
    /// The in-app path that shows the item, relative to `/app` (such as
    /// `/md/<id>` or `/channel/<id>?channel_message_id=<id>`). It must name the item's id.
    pub path: String,
}

/// A made private link.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrivateLinkCreated {
    /// The token for `/app/l/<token>`.
    pub token: String,
}

/// An opened private link, for a viewer with access.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPrivateLink {
    /// The in-app path to open, relative to `/app`.
    pub path: String,
}

/// Whether an item of this kind can have a private link: it must have a
/// per-viewer access check that the link can defer to.
pub fn supports_private_link(entity_type: EntityType) -> bool {
    match entity_type {
        EntityType::Document
        | EntityType::Chat
        | EntityType::Channel
        | EntityType::Project
        | EntityType::EmailThread
        | EntityType::CalendarEvent
        | EntityType::Call
        | EntityType::AgentSession
        | EntityType::Initiative
        | EntityType::CrmPipeline
        | EntityType::CrmCompany
        | EntityType::CrmContact
        | EntityType::Database
        | EntityType::DatabaseRow
        | EntityType::Form
        | EntityType::ExternalChat
        | EntityType::ForeignEntity
        | EntityType::ScheduledAction => true,
        // No per-viewer check to defer to: users and teams are not shared
        // items, a message is reached through its channel, skills through
        // their document, static files are always viewable, and reminders and
        // runtimes are their owner's alone.
        EntityType::User
        | EntityType::Team
        | EntityType::ChannelMessage
        | EntityType::Skill
        | EntityType::StaticFile
        | EntityType::Reminder
        | EntityType::Harness => false,
    }
}

/// Why a private link could not be made or opened.
#[derive(Debug, thiserror::Error)]
pub enum PrivateLinkError {
    /// The request names an unsupported kind or a path that can't be opened.
    #[error("{0}")]
    BadRequest(&'static str),
    /// The caller can't see the item they asked to link to.
    #[error("You do not have access to this item")]
    Forbidden,
    /// No link, or no access to what it points at. The two answer alike so a
    /// link tells someone without access nothing, not even that it exists.
    #[error("Not found")]
    NotFound,
    /// Storage or the access check failed.
    #[error("Could not open the link")]
    Internal(rootcause::Report),
}
