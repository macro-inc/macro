use crate::share_permission::access_level::AccessLevel;
use crate::share_permission::channel_share_permission::{
    ChannelSharePermission, UpdateChannelSharePermission,
};
use model_file_type::FileType;
use serde::{Deserialize, Deserializer};
use utoipa::ToSchema;

pub mod access_level;
pub mod channel_share_permission;
mod link_share;
pub mod team_share;

pub use link_share::LinkShare;

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, ToSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SharePermissionV2 {
    /// The share permission id
    pub id: String,
    /// Who can access the item through its share link
    pub link_share: Option<LinkShare>,
    /// The level of access granted through the share link
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_share_access_level: Option<AccessLevel>,
    /// The explicit access level granted to the owner's team, or `null` when disabled.
    pub team_share_access_level: Option<AccessLevel>,
    /// The owner of the item
    pub owner: String,
    /// The channel share permissions for the item
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_share_permissions: Option<Vec<ChannelSharePermission>>,
}

/// The owner's team link-share preference. `Some(scope)` = the team wants new items link-shared
/// at `scope`; `None` = the team wants link sharing off by default.
/// (Wrapped so call sites can't confuse "no team" with "team says off".)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamLinkShareDefault(pub Option<LinkShare>);

/// A fully resolved link-share setting, so a scope without a level (or the reverse) cannot be
/// copied from one entity onto another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkShareState {
    /// Link sharing is disabled.
    #[default]
    Off,
    /// Anyone matching `scope` who has the link gets `level`.
    On {
        /// Who the link admits.
        scope: LinkShare,
        /// What the link grants.
        level: AccessLevel,
    },
}

/// How a new entity's link share is initialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitialLinkShare {
    /// The owner's team default, at the entity type's level; link sharing off without a team.
    #[default]
    EntityDefault,
    /// Exactly this state, already resolved by the caller. The entity never carries the
    /// team default, not even between creation and a later update.
    Exact(LinkShareState),
}

impl SharePermissionV2 {
    /// Every new item's permission starts here. An agent session held to a
    /// scope that may not share creates items with link sharing off.
    fn new(link_share: Option<LinkShare>, link_share_access_level: Option<AccessLevel>) -> Self {
        let (link_share, link_share_access_level) = if agent_attribution::context::may_share() {
            (link_share, link_share_access_level)
        } else {
            (None, None)
        };
        SharePermissionV2 {
            id: String::new(),
            link_share,
            link_share_access_level,
            team_share_access_level: None,
            owner: String::new(),
            channel_share_permissions: None,
        }
    }

    /// The link share this permission carries. A stored scope without a level reads as `View`,
    /// matching what the repositories write for that pair.
    pub fn link_share_state(&self) -> LinkShareState {
        match self.link_share {
            Some(scope) => LinkShareState::On {
                scope,
                level: self.link_share_access_level.unwrap_or(AccessLevel::View),
            },
            None => LinkShareState::Off,
        }
    }

    /// Exactly `state`, without consulting the owner's team default.
    pub fn from_link_share_state(state: LinkShareState) -> Self {
        match state {
            LinkShareState::Off => Self::new(None, None),
            LinkShareState::On { scope, level } => Self::new(Some(scope), Some(level)),
        }
    }

    /// Resolves the initial link share for a new item. Nothing is link-shared by default: without
    /// a team, link sharing starts off. A team scope → that scope at `team_level`; a team that
    /// turned link sharing off → off.
    fn resolve(
        team_default: Option<TeamLinkShareDefault>,
        team_level: AccessLevel,
    ) -> (Option<LinkShare>, Option<AccessLevel>) {
        match team_default {
            Some(TeamLinkShareDefault(Some(scope))) => (Some(scope), Some(team_level)),
            None | Some(TeamLinkShareDefault(None)) => (None, None),
        }
    }

    /// Creates a new share permission object for a document. Markdown documents (including
    /// tasks) take the team scope at `Edit`; other documents at `View`.
    pub fn new_document_share_permission(
        file_type: Option<FileType>,
        team_default: Option<TeamLinkShareDefault>,
    ) -> Self {
        let team_level = match file_type {
            Some(FileType::Md) => AccessLevel::Edit,
            _ => AccessLevel::View,
        };

        let (link_share, link_share_access_level) = Self::resolve(team_default, team_level);
        Self::new(link_share, link_share_access_level)
    }

    /// Creates a new share permission object for an ai chat
    pub fn new_chat_share_permission(team_default: Option<TeamLinkShareDefault>) -> Self {
        let (link_share, link_share_access_level) = Self::resolve(team_default, AccessLevel::View);
        Self::new(link_share, link_share_access_level)
    }

    /// Creates a new share permission object for a project
    pub fn new_project_share_permission(team_default: Option<TeamLinkShareDefault>) -> Self {
        let (link_share, link_share_access_level) = Self::resolve(team_default, AccessLevel::View);
        Self::new(link_share, link_share_access_level)
    }

    /// Creates a new share permission object for an initiative
    pub fn new_initiative_share_permission(team_default: Option<TeamLinkShareDefault>) -> Self {
        let (link_share, link_share_access_level) = Self::resolve(team_default, AccessLevel::View);
        Self::new(link_share, link_share_access_level)
    }
}

/// Deserializes an optional field while preserving explicit `null` values.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, ToSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSharePermissionRequestV2 {
    /// Who can access the item through its share link. Omit to leave unchanged or pass `null` to
    /// disable link sharing.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub link_share: Option<Option<LinkShare>>,
    /// The link access level. Omit to leave unchanged or pass `null` to reset it to the default
    /// level when a link share exists.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub link_share_access_level: Option<Option<AccessLevel>>,
    /// The explicit team access level. Omit to leave unchanged or pass `null` to disable team
    /// sharing. Only the actual owner may change this setting; `owner` is not an allowed level.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub team_share_access_level: Option<Option<AccessLevel>>,
    /// Any channel share permissions to be created/updated/removed
    pub channel_share_permissions: Option<Vec<UpdateChannelSharePermission>>,
}

impl UpdateSharePermissionRequestV2 {
    /// Whether the update may open or widen a link that admits anyone: it
    /// sets the link public, or changes the link's level without restating it
    /// as a team link or turning it off (an existing public link would get
    /// the new level). An account manager may not: the link outlasts its
    /// access and reaches anybody.
    pub fn opens_public_link(&self) -> bool {
        match self.link_share {
            Some(Some(LinkShare::Public)) => true,
            Some(Some(LinkShare::Team)) | Some(None) => false,
            None => matches!(self.link_share_access_level, Some(Some(_))),
        }
    }
}

#[cfg(test)]
mod test;
