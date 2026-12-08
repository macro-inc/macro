//! Encrypting residential proxies' sign-ins with AWS KMS.
//!
//! [`macro_kms::DirectCipher`]: a username and password are far inside KMS's
//! 4 KB limit, so a data key would buy nothing. Each ciphertext is bound to
//! its proxy by the encryption context, which KMS checks on decrypt, so a
//! sign-in copied onto another proxy's row fails to decrypt; the key policy
//! (`infra/stacks/authentication-service`) only allows calls whose context
//! names the `agent-browser-proxy` purpose.
//!
//! The plaintext is the username's length (2 bytes, big-endian), the
//! username, then the password: unambiguous whatever either holds.

#[cfg(test)]
mod test;

use std::collections::HashMap;

use macro_kms::{
    CipherError, ContextError, DirectCipher, EncryptionContext, Kms, KmsKeyId, Plaintext, Purpose,
    SchemeVersion, SealedDirect,
};
use nom::{IResult, Parser, combinator::rest, multi::length_data, number::complete::be_u16};
use uuid::Uuid;

use team_agents_core::browser_network::ProxySecret;
use team_agents_core::browser_proxies::{ProxyCredentials, ProxyCredentialsCipher};

/// The purpose in every encryption context; the key policy requires it.
const AGENT_BROWSER_PROXY: Purpose = Purpose::new("agent-browser-proxy");

/// The scheme this adapter writes, stored on every row.
const VERSION: SchemeVersion = SchemeVersion::new(1);

/// Why a sign-in could not be encrypted or decrypted. Says nothing of the
/// plaintext.
#[derive(Debug, thiserror::Error)]
pub enum ProxyCredentialsError {
    /// KMS failed or refused, including for a context that doesn't match (a
    /// ciphertext moved to another proxy), or the row's scheme is unknown.
    #[error(transparent)]
    Cipher(#[from] CipherError),
    /// The encryption context could not be built.
    #[error(transparent)]
    Context(#[from] ContextError),
    /// The username is longer than the plaintext format holds.
    #[error("agent browser proxy username is too long")]
    UsernameTooLong,
    /// The decrypted bytes are not a username and password.
    #[error("agent browser proxy sign-in plaintext is malformed")]
    MalformedPlaintext,
}

/// [`ProxyCredentialsCipher`] over KMS.
#[derive(Clone)]
pub struct KmsProxyCredentials<K> {
    cipher: DirectCipher<K>,
}

impl<K> KmsProxyCredentials<K> {
    /// Encrypt under `key` (an ARN or alias), and decrypt with the key each
    /// row recorded.
    pub fn new(kms: K, key: KmsKeyId) -> Self {
        Self {
            cipher: DirectCipher::writer(kms, key),
        }
    }
}

/// The context a proxy's ciphertext is bound to, exactly as rows written
/// since PR #12800 carry it: no version key, and `macro:proxy_id` with an
/// underscore. It stays until a migration re-encrypts those rows under
/// [`EncryptionContext::new`]'s standard layout.
fn context(proxy_id: Uuid) -> Result<EncryptionContext, ContextError> {
    EncryptionContext::unmigrated(
        AGENT_BROWSER_PROXY,
        VERSION,
        HashMap::from([
            ("macro:purpose".to_owned(), "agent-browser-proxy".to_owned()),
            ("macro:proxy_id".to_owned(), proxy_id.to_string()),
        ]),
        None,
    )
}

fn encode(credentials: &ProxyCredentials) -> Result<Plaintext, ProxyCredentialsError> {
    let username = credentials.username.expose().as_bytes();
    let password = credentials.password.expose().as_bytes();
    let length =
        u16::try_from(username.len()).map_err(|_| ProxyCredentialsError::UsernameTooLong)?;

    // Sized up front, so no reallocation leaves a copy behind.
    let mut plaintext = Vec::with_capacity(2 + username.len() + password.len());
    plaintext.extend_from_slice(&length.to_be_bytes());
    plaintext.extend_from_slice(username);
    plaintext.extend_from_slice(password);
    Ok(Plaintext::new(plaintext))
}

fn fields(input: &[u8]) -> IResult<&[u8], (&[u8], &[u8])> {
    (length_data(be_u16), rest).parse(input)
}

fn decode(plaintext: &[u8]) -> Result<ProxyCredentials, ProxyCredentialsError> {
    let (_, (username, password)) =
        fields(plaintext).map_err(|_| ProxyCredentialsError::MalformedPlaintext)?;
    let text = |bytes: &[u8]| {
        std::str::from_utf8(bytes)
            .map(|text| ProxySecret::new(text.to_owned()))
            .map_err(|_| ProxyCredentialsError::MalformedPlaintext)
    };
    Ok(ProxyCredentials {
        username: text(username)?,
        password: text(password)?,
    })
}

impl<K: Kms + 'static> ProxyCredentialsCipher for KmsProxyCredentials<K> {
    type Err = ProxyCredentialsError;

    async fn encrypt(
        &self,
        proxy_id: Uuid,
        credentials: &ProxyCredentials,
    ) -> Result<SealedDirect, Self::Err> {
        let plaintext = encode(credentials)?;
        Ok(self.cipher.seal(&context(proxy_id)?, &plaintext).await?)
    }

    async fn decrypt(
        &self,
        proxy_id: Uuid,
        encrypted: &SealedDirect,
    ) -> Result<ProxyCredentials, Self::Err> {
        // A row from an unknown scheme is refused before KMS.
        let plaintext = self.cipher.open(&context(proxy_id)?, encrypted).await?;
        decode(plaintext.expose())
    }
}
