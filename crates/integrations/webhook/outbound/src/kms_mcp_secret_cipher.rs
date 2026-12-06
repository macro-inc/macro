//! KMS encryption of MCP subscription signing secrets.
#[cfg(test)]
#[path = "kms_mcp_secret_cipher_test.rs"]
mod test;

use macro_kms::{
    ContextKey, DirectCipher, EncryptionContext, Kms, KmsCiphertext, KmsKeyArn, KmsKeyId,
    Plaintext, Purpose, SchemeVersion, SealedDirect,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize as _;
use webhook_core::mcp::models::{McpDeliveryProfile, McpSecretCiphertext};
use webhook_core::mcp::ports::McpSecretCipher;
use webhook_signature::standard::SigningSecret;

/// Names the purpose in the encryption context, so no other feature's
/// ciphertext under the same key decrypts as a subscription secret.
const PURPOSE: Purpose = Purpose::new("mcp-event-subscription-secret");

/// The encryption scheme this adapter writes for an MCP subscription.
const ENCRYPTION_VERSION: SchemeVersion = SchemeVersion::new(1);

/// The scheme for a ChatGPT subscription: the same encryption under another
/// version, which a build from before delivery profiles refuses to decrypt.
/// Such a build would deliver the row as an MCP one, unredacted; with this
/// it cannot sign, so it delivers nothing.
const CHATGPT_ENCRYPTION_VERSION: SchemeVersion = SchemeVersion::new(2);

/// Binds the subscriber, so a row moved to another user does not decrypt.
const USER_ID: ContextKey = ContextKey::new("user-id");

/// Direct `kms:Encrypt` of the `whsec_` secret (well under KMS's 4 KB
/// limit). The agent harness encrypts with its MCP OAuth key when an agent
/// subscribes; the document storage service, which delivers, only decrypts,
/// naming the key the row recorded.
#[derive(Clone)]
pub struct KmsMcpSecretCipher<K> {
    cipher: DirectCipher<K>,
}

impl<K> KmsMcpSecretCipher<K> {
    /// Encrypts under `key`, and decrypts under the key each row recorded.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            cipher: DirectCipher::writer(kms, key),
        }
    }

    /// Only decrypts, under the key each row recorded.
    pub fn reader(kms: K) -> Self {
        Self {
            cipher: DirectCipher::reader(kms),
        }
    }
}

/// A secret could not be encrypted or decrypted.
///
/// Opaque: the detail belongs in CloudTrail.
#[derive(Debug, thiserror::Error)]
#[error("mcp subscription secret cipher failed")]
pub struct McpSecretCipherError;

fn encryption_context(
    user_id: &MacroUserIdStr<'static>,
    version: SchemeVersion,
) -> Result<EncryptionContext, McpSecretCipherError> {
    EncryptionContext::new(PURPOSE, version, &[(USER_ID, user_id.as_ref())])
        .map_err(|_| McpSecretCipherError)
}

/// The stored blob as KMS ciphertext. It came from KMS when the secret was
/// encrypted and travels as bytes in the row and queue message, so it is
/// decoded the way `macro_kms` decodes any stored ciphertext.
fn stored_ciphertext(bytes: &[u8]) -> Result<KmsCiphertext, McpSecretCipherError> {
    let stored =
        serde::de::value::SeqDeserializer::<_, serde::de::value::Error>::new(bytes.iter().copied());
    KmsCiphertext::deserialize(stored).map_err(|_| McpSecretCipherError)
}

impl<K: Kms + Clone + 'static> McpSecretCipher for KmsMcpSecretCipher<K> {
    type Err = McpSecretCipherError;

    async fn encrypt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        profile: McpDeliveryProfile,
        secret: &SigningSecret,
    ) -> Result<McpSecretCiphertext, Self::Err> {
        let version = match profile {
            McpDeliveryProfile::Mcp => ENCRYPTION_VERSION,
            McpDeliveryProfile::Chatgpt => CHATGPT_ENCRYPTION_VERSION,
        };
        let plaintext = Plaintext::new(secret.expose().as_bytes().to_vec());
        let sealed = self
            .cipher
            .seal(&encryption_context(user_id, version)?, &plaintext)
            .await
            .map_err(|_| McpSecretCipherError)?;
        Ok(McpSecretCiphertext {
            ciphertext: sealed.ciphertext.as_bytes().to_vec(),
            kms_key_id: sealed.kms_key_id.into(),
            encryption_version: sealed.version.get(),
        })
    }

    async fn decrypt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        ciphertext: &McpSecretCiphertext,
    ) -> Result<SigningSecret, Self::Err> {
        let version = SchemeVersion::new(ciphertext.encryption_version);
        if ![ENCRYPTION_VERSION, CHATGPT_ENCRYPTION_VERSION].contains(&version) {
            return Err(McpSecretCipherError);
        }
        let sealed = SealedDirect {
            ciphertext: stored_ciphertext(&ciphertext.ciphertext)?,
            kms_key_id: KmsKeyArn::new(ciphertext.kms_key_id.clone())
                .map_err(|_| McpSecretCipherError)?,
            version,
        };
        let plaintext = self
            .cipher
            .open(&encryption_context(user_id, version)?, &sealed)
            .await
            .map_err(|_| McpSecretCipherError)?
            .into_secret_string()
            .map_err(|_| McpSecretCipherError)?;
        SigningSecret::parse(plaintext.expose()).map_err(|_| McpSecretCipherError)
    }
}
