//! Ports (trait contracts) for the user API key domain.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use crate::models::{CreatedUserApiKey, UserApiKey, UserApiKeyError, UserApiKeyId, UserApiKeyInfo};

/// Outbound persistence port for user API keys.
///
/// Every mutating and listing method is scoped to a user: a key belonging to
/// someone else simply misses rather than erroring.
pub trait UserApiKeysRepo: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Persist a newly minted key for the user. `hash` is SHA-256 of the secret.
    fn insert_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: UserApiKeyId,
        name: &str,
        hash: &[u8; 32],
        expires_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<UserApiKeyInfo, Self::Err>> + Send;

    /// Count the keys currently in the user's collection.
    fn count_keys(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<i64, Self::Err>> + Send;

    /// List the user's keys as id, name, created_at, and expires_at, newest first.
    fn list_keys(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<UserApiKeyInfo>, Self::Err>> + Send;

    /// Remove one of the user's keys by id. Returns `true` when a row was removed.
    fn delete_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: UserApiKeyId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Atomically replace the user's keys with this name by a new key.
    /// Concurrent replacements for a user run one at a time, so exactly one of
    /// the keys they return stays live.
    fn replace_keys_named(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: UserApiKeyId,
        name: &str,
        hash: &[u8; 32],
    ) -> impl Future<Output = Result<UserApiKeyInfo, Self::Err>> + Send;

    /// Persist a newly minted key for the user unless they already hold a key
    /// with this name; `None` then, and the existing key stays live. Runs one
    /// at a time per user with [Self::replace_keys_named], so racing calls
    /// never leave two keys with the name.
    fn insert_key_unless_named(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: UserApiKeyId,
        name: &str,
        hash: &[u8; 32],
    ) -> impl Future<Output = Result<Option<UserApiKeyInfo>, Self::Err>> + Send;

    /// Remove the user's keys with this name that were made before the
    /// user's key of that name whose hash is `hash`; that key and newer ones
    /// stay. Nothing goes when the user has no such key. Returns how many
    /// were removed.
    fn delete_keys_named_before(
        &self,
        user_id: &MacroUserIdStr<'_>,
        name: &str,
        hash: &[u8; 32],
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;

    /// Owner of a key. Authenticate-by-key is implemented by
    /// `macro_authorization`'s `PgUserApiKeyAuthorizationRepo`.
    ///
    /// Looks up by SHA-256 of the presented secret. Not exposed through
    /// [UserApiKeyService] in this slice.
    fn find_user_id_by_key(
        &self,
        key: &UserApiKey,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// Inbound service port: the user API key API used by drivers (HTTP).
pub trait UserApiKeyService: Send + Sync + 'static {
    /// Mint a new key for the user. The full secret is returned here and
    /// nowhere else.
    fn create_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        name: &str,
        expires_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<CreatedUserApiKey, UserApiKeyError>> + Send;

    /// Mint a new key and revoke the user's earlier keys with the same name,
    /// atomically, so repeating or racing this always leaves one live key.
    fn replace_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        name: &str,
    ) -> impl Future<Output = Result<CreatedUserApiKey, UserApiKeyError>> + Send;

    /// Mint a key with this name unless the user already holds one. `None`
    /// then: the existing key stays live, since its secret can't be shown again.
    fn create_key_once(
        &self,
        user_id: &MacroUserIdStr<'_>,
        name: &str,
    ) -> impl Future<Output = Result<Option<CreatedUserApiKey>, UserApiKeyError>> + Send;

    /// Revoke the user's keys with this name minted before `key`, one of
    /// theirs under that name, so the holder of `key` retires the keys it
    /// replaces; `key` and newer ones stay live, and a `key` that isn't
    /// theirs under the name revokes nothing. How many were revoked.
    fn revoke_named_before(
        &self,
        user_id: &MacroUserIdStr<'_>,
        name: &str,
        key: &UserApiKey,
    ) -> impl Future<Output = Result<u64, UserApiKeyError>> + Send;

    /// List the user's keys as id, name, and created_at.
    fn list_keys(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<UserApiKeyInfo>, UserApiKeyError>> + Send;

    /// Delete one of the user's keys by opaque id. [UserApiKeyError::NotFound]
    /// when the key does not exist in the caller's collection.
    fn delete_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: UserApiKeyId,
    ) -> impl Future<Output = Result<(), UserApiKeyError>> + Send;
}
