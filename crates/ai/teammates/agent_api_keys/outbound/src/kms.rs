#[cfg(test)]
mod test;

use macro_kms::{
    ContextKey, DirectCipher, EncryptionContext, Kms, KmsKeyId, Plaintext, Purpose, SchemeVersion,
    SealedDirect,
};
use macro_uuid::Uuid;

use agent_api_keys_core::{AgentKeyCipher, AgentKeyError, ModelProvider, ProviderApiKey, Result};

/// Direct `kms:Encrypt` under the Cursor key's CMK: a provider key is far
/// below KMS's 4 KB limit, the authentication service that saves agent keys
/// already encrypts with that CMK, and the agent harness that reads them
/// already decrypts with it.
///
/// The context binds the agent and the provider, so KMS refuses a row moved
/// to another agent or relabelled as another provider's key.
pub struct KmsAgentKeyCipher<K> {
    cipher: DirectCipher<K>,
}

impl<K> KmsAgentKeyCipher<K> {
    /// Encrypts under `key` and decrypts: the authentication service.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            cipher: DirectCipher::writer(kms, key),
        }
    }

    /// Decrypts only, with the key each row recorded: the agent harness,
    /// which never saves a key.
    pub fn reader(kms: K) -> Self {
        Self {
            cipher: DirectCipher::reader(kms),
        }
    }
}

const AGENT_API_KEY: Purpose = Purpose::new("agent-api-key");
const VERSION: SchemeVersion = SchemeVersion::new(1);
const BOT_ID: ContextKey = ContextKey::new("bot-id");
const PROVIDER: ContextKey = ContextKey::new("provider");

/// The one place an agent key's context is built.
fn context(bot_id: Uuid, provider: ModelProvider) -> Result<EncryptionContext> {
    EncryptionContext::new(
        AGENT_API_KEY,
        VERSION,
        &[(BOT_ID, &bot_id.to_string()), (PROVIDER, provider.as_str())],
    )
    .map_err(|_| AgentKeyError::Cipher)
}

#[async_trait::async_trait]
impl<K: Kms + 'static> AgentKeyCipher for KmsAgentKeyCipher<K> {
    async fn encrypt(&self, bot_id: Uuid, key: &ProviderApiKey) -> Result<SealedDirect> {
        let plaintext = Plaintext::new(key.expose().as_bytes().to_vec());
        self.cipher
            .seal(&context(bot_id, key.provider())?, &plaintext)
            .await
            .map_err(|_| AgentKeyError::Cipher)
    }

    async fn decrypt(
        &self,
        bot_id: Uuid,
        provider: ModelProvider,
        sealed: &SealedDirect,
    ) -> Result<ProviderApiKey> {
        let plaintext = self
            .cipher
            .open(&context(bot_id, provider)?, sealed)
            .await
            .map_err(|_| AgentKeyError::Cipher)?
            .into_secret_string()
            .map_err(|_| AgentKeyError::Cipher)?;
        ProviderApiKey::parse(provider, plaintext.expose()).map_err(|_| AgentKeyError::Cipher)
    }
}
