//! Validated vault identities and metadata; secret buffers erase themselves on drop.
use chrono::{DateTime, Utc};
use password_import::vault;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Vault item identity, UUIDv7 for new items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(transparent)]
#[schema(as=PasswordItemId)]
pub struct ItemId(
    /// Validated UUID identifying a vault item.
    pub Uuid,
);

/// Team isolation boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(transparent)]
#[schema(as=PasswordTeamId)]
pub struct TeamId(
    /// Validated UUID identifying a Macro team.
    pub Uuid,
);

/// Authenticated human identity. Constructed by the authentication adapter.
#[derive(Clone)]
pub struct Actor {
    /// Authenticated Macro user identity; never a provider credential.
    pub user_id: macro_user_id::user_id::MacroUserIdStr<'static>,
}

/// Owned sensitive text. Deliberately does not implement Debug or Display.
#[derive(Clone, Default, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, utoipa::ToSchema)]
#[serde(transparent)]
#[schema(as=PasswordSecretString)]
pub struct SecretString(
    /// Sensitive owned text; do not log, debug, or persist outside the provider.
    pub String,
);

/// Secret payload; never persisted in the metadata database or traced.
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as=PasswordSecretValues)]
pub struct SecretValues {
    /// Account identifier; authorized humans may resolve it separately from confidential values.
    pub username: SecretString,
    /// Private credential, zeroized when the owned buffer is dropped.
    pub password: SecretString,
    /// Private free-form notes, stored only by the secret provider.
    pub notes: SecretString,
    /// Additional private fields, including their labels.
    pub fields: Vec<SecretField>,
    /// Card items only: a write of any other kind with it is invalid. Absent on
    /// cards saved before it; a metadata-only kind change leaves it stored, unread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_expiry: Option<CardExpiry>,
}

/// One private custom field.
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as=PasswordSecretField)]
pub struct SecretField {
    /// Private field label, stored alongside its value in OpenBao.
    pub label: String,
    /// Private field content.
    pub value: SecretString,
}

/// Product template. Values use the same protected representation for every template.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=PasswordItemKind)]
pub enum ItemKind {
    /// Website or application login.
    Login,
    /// Payment-card template.
    Card,
    /// Private note template.
    Note,
    /// Identity-document template.
    Identity,
    /// API credential template.
    Api,
    /// Standalone time-based verification code for an account kept elsewhere.
    VerificationCode,
}

/// Searchable display fields, without any credential values.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as=PasswordItemFields)]
pub struct ItemMetadata {
    /// Identity of this resource within its team.
    pub id: ItemId,
    /// Team namespace and authorization boundary.
    pub team_id: TeamId,
    /// Searchable display name; must not contain credential values.
    pub name: String,
    /// Item template or grantee category.
    pub kind: ItemKind,
    /// Optional searchable website URL, without embedded credentials.
    pub url: Option<LoginUrl>,
    /// Optional folder belonging to this same team.
    pub folder_id: Option<Uuid>,
    /// The current viewer's private favorite in responses; legacy initial flag in storage.
    pub favorite: bool,
    /// Committed provider value version.
    pub version: i32,
    /// Whether the item has an enrolled verification-code seed.
    pub has_totp: bool,
    /// Whether the item currently has explicit grants.
    pub shared: bool,
    /// Number of distinct explicitly shared recipients; a team grant counts once.
    #[serde(default)]
    #[schema(required)]
    pub share_count: usize,
    /// Resource creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Most recent metadata modification timestamp.
    pub updated_at: DateTime<Utc>,
    /// Most recent protected disclosure timestamp, when available.
    pub last_used_at: Option<DateTime<Utc>>,
}

/// Actor-specific response capabilities, never part of persisted metadata or write intents.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordItemMetadata)]
pub struct ItemView {
    /// Stored display fields, without confidential values or derived authority.
    #[serde(flatten)]
    pub metadata: ItemMetadata,
    /// Whether this caller may change grants or delete the team item now.
    pub can_manage: bool,
    /// Whether this caller may edit item fields or verification-code enrollment now.
    pub can_edit: bool,
    /// Whether the team has an explicit grant, independent of direct recipients.
    pub shared_with_team: bool,
    /// Where and how agents may send the value as a credential, pinned by an
    /// agent; read-only here, cleared through `DELETE items/{item}/credential-use`.
    #[serde(rename = "credentialUse")]
    pub credential_use: Option<super::agent::credential::CredentialUse>,
    /// The card's network, read from its current number; absent for other
    /// kinds and for cards not saved or revealed since brands were recorded.
    pub card_brand: Option<CardBrand>,
}
impl std::ops::Deref for ItemView {
    type Target = ItemMetadata;
    fn deref(&self) -> &Self::Target {
        &self.metadata
    }
}

/// Mutation without provider-specific representations.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as=PasswordWriteItem)]
pub struct WriteItem {
    /// UUIDv7 identifying one logical save across uncertain retries.
    pub operation_id: Uuid,
    /// Searchable display name; must not contain credential values.
    pub name: String,
    /// Item template or grantee category.
    pub kind: ItemKind,
    /// Optional searchable website URL, without embedded credentials.
    pub url: Option<LoginUrl>,
    /// Optional folder belonging to this same team.
    pub folder_id: Option<Uuid>,
    /// Initial creator preference on create; ignored on update. Use the favorite endpoint afterward.
    pub favorite: bool,
    /// Create without the default team edit grant. Updates preserve existing grants.
    #[serde(default)]
    pub private: bool,
    /// Version observed by the editor; absent only for creation.
    pub expected_version: Option<i32>,
    /// Private payload; never serialize into the metadata repository.
    pub values: SecretValues,
}

impl WriteItem {
    /// Bound metadata and secret allocation before any persistence.
    pub fn validate(&self) -> Result<(), Error> {
        if self.operation_id.get_version_num() != 7 {
            return Err(Error::Invalid);
        }
        if self.name.trim().is_empty()
            || self.name.len() > vault::MAX_NAME_BYTES
            || self.values.fields.len() > vault::MAX_FIELDS
        {
            return Err(Error::Invalid);
        }
        if self.values.password.0.len() > vault::MAX_VALUE_BYTES
            || self.values.username.0.len() > vault::MAX_VALUE_BYTES
            || self.values.notes.0.len() > vault::MAX_VALUE_BYTES
            || self.values.fields.iter().any(|field| {
                field.label.len() > vault::MAX_LABEL_BYTES
                    || field.value.0.len() > vault::MAX_VALUE_BYTES
            })
        {
            return Err(Error::Invalid);
        }
        if self.values.card_expiry.is_some() && !matches!(self.kind, ItemKind::Card) {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

/// Explicit grant within a team vault.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as=PasswordGrant)]
pub struct Grant {
    /// Item template or grantee category.
    pub kind: GranteeKind,
    /// Identity of this resource within its team.
    pub id: String,
    /// Maximum capability granted to the named recipient.
    pub permission: Permission,
}
/// Grant recipient category. Agent grants are managed only through the agent
/// access routes and never appear in, or count toward, human sharing.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=PasswordGranteeKind)]
pub enum GranteeKind {
    /// An existing human member of the vault team.
    User,
    /// All current members of the vault team.
    Team,
    /// One directory-admitted agent account; never matches human access.
    Agent,
}
/// Grant capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=PasswordPermission)]
pub enum Permission {
    /// Read metadata and request protected disclosure.
    View,
    /// View and edit the item, without creator or administrator grant management.
    Edit,
}
/// Internal metadata record with authorization facts.
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    /// Searchable fields only; excludes all private payloads.
    pub metadata: ItemMetadata,
    /// Immutable creator; ownership remains with the team after this person leaves.
    pub user_id: macro_user_id::user_id::MacroUserIdStr<'static>,
    /// Explicit recipients and their item capabilities.
    pub grants: Vec<Grant>,
    /// Deletion fence; prevents reads and delayed-write resurrection.
    pub deleting: bool,
    /// Metadata revision used to preserve later edits during recovery.
    pub revision: i64,
    /// Active generation of the TOTP enrollment; never a seed.
    pub totp_key_id: Option<TotpKeyId>,
    /// Pinned agent credential use. Absent in intents written before it existed.
    #[serde(default)]
    pub credential_use: Option<super::agent::credential::CredentialUse>,
    /// Brand of the card's number, stored beside the record and never in a
    /// write intent: it is derived from values, which intents don't hold.
    #[serde(skip)]
    pub card_brand: Option<DerivedCardBrand>,
}
/// Folder names are metadata only.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordFolder)]
pub struct Folder {
    /// Identity of this resource within its team.
    pub id: Uuid,
    /// Team namespace and authorization boundary.
    pub team_id: TeamId,
    /// Searchable display name; must not contain credential values.
    pub name: String,
    /// Containing folder in the same team; absent for a top-level folder.
    pub parent_id: Option<Uuid>,
}
/// Bounded audit entry, correlated by opaque item/event IDs.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordActivity)]
pub struct Activity {
    /// Identity of this resource within its team.
    pub id: Uuid,
    /// Item associated with this activity.
    pub item_id: ItemId,
    /// Authenticated Macro user identity; never a provider credential.
    pub user_id: String,
    /// Fixed operation category; never derived from secret contents.
    pub action: Action,
    /// Time this activity was recorded.
    pub occurred_at: DateTime<Utc>,
}
/// Only fixed event names enter the audit index.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=PasswordAction)]
pub enum Action {
    /// Item created.
    Create,
    /// Item metadata or value version updated.
    Update,
    /// Item deletion requested.
    Delete,
    /// Protected value disclosure requested.
    Reveal,
    /// Protected clipboard disclosure requested.
    Copy,
    /// Explicit recipients changed.
    Share,
    /// Verification-code seed enrolled or replaced.
    TotpSetup,
    /// Verification-code seed removed.
    TotpRemove,
    /// Current verification code requested.
    TotpCode,
}
/// Secret response used only by explicit reveal/copy routes.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordRevealed)]
pub struct Revealed {
    /// Private payload; never serialize into the metadata repository.
    pub values: SecretValues,
    /// Committed provider value version.
    pub version: i32,
}
/// Current account identifier, without confidential credentials or custom fields.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordUsername)]
pub struct Username {
    /// Account identifier stored only in the provider and resolved for authorized humans.
    pub username: SecretString,
    /// Committed version used to resolve this identifier.
    pub version: i32,
}
/// Immutable provider version metadata, without historic values.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordVersion)]
pub struct Version {
    /// Committed provider value version.
    pub version: i32,
    /// Resource creation timestamp.
    pub created_at: String,
}
/// Current TOTP output is confidential, just like a password.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as=PasswordTotpCode)]
pub struct TotpCode {
    /// Current confidential verification code.
    pub code: SecretString,
    /// Verification-code period in seconds.
    pub period: u32,
}
/// Sanitized domain failures. Provider messages may contain secrets, so are discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("vault item not found")]
    /// Resource absent or hidden by its authorization boundary.
    NotFound,
    #[error("vault access denied")]
    /// Authenticated caller lacks the required capability.
    Forbidden,
    #[error("invalid vault request")]
    /// Request violates a validated domain invariant.
    Invalid,
    #[error("vault version conflict")]
    /// Observed version or retry operation no longer matches.
    Conflict,
    #[error("folder no longer exists")]
    /// The referenced folder was deleted; the caller must choose another folder.
    FolderMissing,
    #[error("vault is busy; retry the request")]
    /// Lease admission or the team lease is currently held by another operation.
    Busy,
    #[error("vault provider unavailable")]
    /// Provider, metadata storage, or rollout evaluation is unavailable.
    Unavailable,
    #[error("team vault is not provisioned")]
    /// The team's provider namespace does not exist yet; retrying cannot help.
    NotProvisioned,
    #[error("team vault is being set up; retry the request")]
    /// Automatic setup of the team's vault has started and not finished yet.
    SettingUp,
    #[error("team vault setup failed")]
    /// The team's vault exists with a configuration setup must not change.
    SetupFailed,
    #[error("team vault needs recovery")]
    /// The team's vault existed and is now missing; only an operator recovers it.
    NeedsRecovery,
}

/// How far automatic setup of a team's vault has come. Without a row the
/// team's vault has never been needed; its first save sets it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultSetupState {
    /// Setup was requested and has not finished; the resume worker retries it.
    SettingUp,
    /// Setup confirmed the vault.
    Ready,
    /// The vault exists with a configuration setup must not change.
    Failed,
    /// The vault existed and is now missing.
    NeedsRecovery,
}

/// A setup the resume worker should attempt now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueVaultSetup {
    /// The team whose vault is being set up.
    pub team: TeamId,
    /// Trace id of the write that requested the setup, if it had one.
    pub requested_trace_id: Option<String>,
}

/// A team's vault readiness, as the API reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PasswordVaultReadiness)]
pub struct VaultReadiness {
    /// Setup progress.
    pub state: VaultReadinessState,
    /// Why setup failed; present only when `state` is `failed`.
    pub reason: Option<VaultFailureReason>,
}

/// Setup progress of a team's vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordVaultReadinessState)]
pub enum VaultReadinessState {
    /// No vault yet; the team's first save sets it up automatically.
    NotStarted,
    /// Setup has started; saves succeed once it finishes.
    SettingUp,
    /// The vault is set up.
    Ready,
    /// Setup cannot finish without an operator.
    Failed,
}

/// Why a team's vault setup failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordVaultFailureReason)]
pub enum VaultFailureReason {
    /// The vault exists with a configuration setup must not change.
    Incompatible,
    /// The vault existed and is now missing.
    NeedsRecovery,
}

impl From<Option<VaultSetupState>> for VaultReadiness {
    fn from(state: Option<VaultSetupState>) -> Self {
        let (state, reason) = match state {
            None => (VaultReadinessState::NotStarted, None),
            Some(VaultSetupState::SettingUp) => (VaultReadinessState::SettingUp, None),
            Some(VaultSetupState::Ready) => (VaultReadinessState::Ready, None),
            Some(VaultSetupState::Failed) => (
                VaultReadinessState::Failed,
                Some(VaultFailureReason::Incompatible),
            ),
            Some(VaultSetupState::NeedsRecovery) => (
                VaultReadinessState::Failed,
                Some(VaultFailureReason::NeedsRecovery),
            ),
        };
        Self { state, reason }
    }
}

/// A metadata-only change never reads or writes a secret value.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as=PasswordPatchItem)]
pub struct PatchItem {
    /// Searchable display name; must not contain credential values.
    pub name: String,
    /// Item template or grantee category.
    pub kind: ItemKind,
    /// Optional searchable website URL, without embedded credentials.
    pub url: Option<LoginUrl>,
    /// Optional folder belonging to this same team.
    pub folder_id: Option<Uuid>,
    /// Legacy accepted field, ignored; change private preferences through the favorite endpoint.
    pub favorite: bool,
    /// Version observed by the editor; absent only for creation.
    pub expected_version: i32,
}

/// A public HTTP(S) login URL; credentials and userinfo are rejected before indexing.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type=String,as=PasswordLoginUrl)]
pub struct LoginUrl(String);
impl TryFrom<String> for LoginUrl {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        // The import preview applies the same rule, so its counts hold here.
        if !vault::is_login_url(&value) {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }
}
impl From<LoginUrl> for String {
    fn from(value: LoginUrl) -> Self {
        value.0
    }
}

/// Unique TOTP enrollment generation; replacing a key always creates a new identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TotpKeyId(pub Uuid);
/// A durable retired or uncommitted enrollment ready for delayed erasure.
#[derive(Clone, Copy, Debug)]
pub struct TotpCleanup {
    /// Team namespace containing the enrollment.
    pub team_id: TeamId,
    /// Item whose lifecycle owns this enrollment.
    pub item_id: ItemId,
    /// Unique generation that may be erased after rechecking its retirement.
    pub key_id: TotpKeyId,
}

mod card;
mod import;
pub use card::*;
pub use import::*;
