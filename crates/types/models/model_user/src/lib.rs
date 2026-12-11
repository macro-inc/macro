use serde::{Deserialize, Serialize};
use std::collections::HashSet;

mod language;

pub use language::Language;

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug)]
pub struct UserPermission {
    /// The role the permission is for
    pub role_id: String,
    /// The permission itself
    pub permission_id: String,
}

/// Used to store information about the user
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct UserContext {
    /// The user id
    pub user_id: String,
    /// The user's fusion auth id
    pub fusion_user_id: String,
    /// The permissions of the user
    pub permissions: Option<HashSet<String>>,
    /// The organization id of the user
    pub organization_id: Option<i32>,
}

impl Default for UserContext {
    fn default() -> Self {
        Self {
            user_id: "".to_string(),
            fusion_user_id: "".to_string(),
            permissions: None,
            organization_id: None,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug)]
pub struct UserInfo {
    pub id: String,
    pub email: String,
    pub organization_id: Option<i32>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug)]
pub struct UserInfoWithMacroUserId {
    pub id: String,
    pub email: String,
    pub organization_id: Option<i32>,
    pub macro_user_id: Option<uuid::Uuid>,
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct UserProfilePicture {
    pub id: String,
    pub url: String,
    pub checksum: Option<String>,
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct ProfilePictures {
    pub pictures: Vec<UserProfilePicture>,
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct ProfilePictureQueryParams {
    pub url: String,
}

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, utoipa::ToSchema)]
pub struct UserName {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// Whether this is an agent account rather than a person.
    #[serde(default)]
    pub is_agent: bool,
    /// Whether the account can still act. A removed agent teammate's account
    /// is deactivated: it stays, with what it shared, but answers nothing.
    #[serde(default)]
    pub status: AccountStatus,
    /// The address to show and copy for this account. A person's is the
    /// email their id carries; an agent teammate's is its mailbox address,
    /// and it has none until its mailbox is made. Never an address under
    /// `.invalid`, the placeholder an agent teammate's account is made with.
    #[serde(default)]
    pub email: Option<String>,
}

/// Whether an account is active or deactivated, or doesn't exist yet.
#[derive(
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Copy,
    Default,
    Eq,
    PartialEq,
    Debug,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    /// The account can act.
    #[default]
    Active,
    /// The account was deactivated (`"User"."deactivatedAt"` is set).
    Deactivated,
    /// No account has this id yet, as for someone invited by address who
    /// hasn't signed up; the name, if any, is from the viewer's contacts.
    NoAccount,
}

impl AccountStatus {
    /// The status an account's deactivation time gives it.
    pub fn from_deactivated(deactivated: bool) -> Self {
        if deactivated {
            Self::Deactivated
        } else {
            Self::Active
        }
    }
}

// HACK: the zod generator on the FE only likes objects, not arrays, so we build silly structs like these
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, utoipa::ToSchema, Default)]
pub struct UserNames {
    pub names: Vec<UserName>,
}

#[derive(serde::Deserialize, Debug, utoipa::IntoParams, utoipa::ToSchema)]
pub struct PutUserNameQueryParams {
    /// First Name of user
    pub first_name: Option<String>,
    /// Last Name of user
    pub last_name: Option<String>,
}

/// The interface language a user picked for themselves. `None` follows their
/// team's language, else their browser's.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, utoipa::ToSchema)]
pub struct UserLanguage {
    /// The user's language, or `None` to use the team's, else the browser's.
    pub language: Option<Language>,
}
