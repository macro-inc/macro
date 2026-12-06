//! Wrapping an account's data key with KMS, through `macro_kms`.
//!
//! A long-lived data key per account ([`macro_kms::DataKeyWrapper`]), not
//! direct KMS calls: a device store is thousands of small values written on
//! every message, far too many for a KMS call each. KMS is called once per
//! account to generate the data key (`GenerateDataKey`) and once each time a
//! replica takes the account's lease (`Decrypt`); everything else is local
//! AES-GCM under that key (see [`crate::cipher`]).
//!
//! The wrapped key is bound by its encryption context to one user and one
//! account, and KMS enforces it: a `whatsapp_device` row copied to another
//! account does not unwrap.

#[cfg(test)]
mod test;

use macro_kms::{
    ContextKey, DataKey, DataKeyWrapper, EncryptionContext, Kms, KmsKeyId, Purpose, SchemeVersion,
    WrappedDataKey,
};
use uuid::Uuid;

use crate::error::WhatsAppStoreError;

/// Names the purpose in the encryption context, so a data key from another
/// feature cannot be unwrapped as a WhatsApp one even under the same KMS key.
const WHATSAPP_SESSION: Purpose = Purpose::new("whatsapp-session");
const USER_ID: ContextKey = ContextKey::new("user-id");
const ACCOUNT_ID: ContextKey = ContextKey::new("account-id");

/// The scheme this crate writes, stored as `whatsapp_device.encryption_version`
/// so a second scheme can be added without a migration.
pub const ENCRYPTION_VERSION: SchemeVersion = SchemeVersion::new(1);

/// The encryption context of an account's data key.
///
/// The one place it is built, so it cannot be built two slightly different
/// ways: a context that differs at all is a key nothing can unwrap again.
pub(crate) fn encryption_context(
    user_id: &str,
    account_id: Uuid,
) -> Result<EncryptionContext, WhatsAppStoreError> {
    Ok(EncryptionContext::new(
        WHATSAPP_SESSION,
        ENCRYPTION_VERSION,
        &[(USER_ID, user_id), (ACCOUNT_ID, &account_id.to_string())],
    )?)
}

/// Generates and unwraps accounts' data keys under one KMS key.
///
/// Unwraps only with the configured key, never the id a row recorded: a blob
/// wrapped under any other key is refused even if this role could use that
/// key, so changing the key means relinking the accounts. The key must be
/// separate from the Cursor and Microsoft ones: whatever can unwrap WhatsApp
/// data keys can read every linked account's sessions.
#[derive(Clone)]
pub struct WhatsAppDataKeys<KeyService> {
    wrapper: DataKeyWrapper<KeyService>,
}

impl<KeyService> WhatsAppDataKeys<KeyService> {
    /// Generates data keys under `key`, and unwraps them only with `key`.
    pub fn new(kms: KeyService, key: KmsKeyId) -> Self {
        Self {
            wrapper: DataKeyWrapper::pinned(kms, key),
        }
    }
}

impl<KeyService: Kms> WhatsAppDataKeys<KeyService> {
    /// A fresh data key bound to `context`, and its wrapped form to store.
    pub(crate) async fn generate(
        &self,
        context: &EncryptionContext,
    ) -> Result<(DataKey, WrappedDataKey), WhatsAppStoreError> {
        Ok(self.wrapper.generate(context).await?)
    }

    /// Unwraps a stored data key. A version this build cannot read is refused
    /// before calling KMS; KMS refuses unless `context` matches.
    pub(crate) async fn unwrap(
        &self,
        context: &EncryptionContext,
        wrapped: &WrappedDataKey,
    ) -> Result<DataKey, WhatsAppStoreError> {
        Ok(self.wrapper.unwrap(context, wrapped).await?)
    }
}
