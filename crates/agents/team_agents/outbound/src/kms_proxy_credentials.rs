//! Encrypting residential proxies' sign-ins with AWS KMS.
//!
//! `kms:Encrypt` directly, as `cursor_api_key` does: a username and password
//! are far inside KMS's 4 KB limit, so a data key would buy nothing. Each
//! ciphertext is bound to its proxy by the encryption context, which KMS
//! checks on decrypt, so a sign-in copied onto another proxy's row fails to
//! decrypt; the key policy (`infra/stacks/authentication-service`) only
//! allows calls whose context names the `agent-browser-proxy` purpose.
//!
//! The plaintext is the username's length (2 bytes, big-endian), the
//! username, then the password: unambiguous whatever either holds.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::future::Future;

use aws_sdk_kms::primitives::Blob;
use nom::{IResult, Parser, combinator::rest, multi::length_data, number::complete::be_u16};
use uuid::Uuid;
use zeroize::Zeroizing;

use team_agents_core::browser_network::ProxySecret;
use team_agents_core::browser_proxies::{
    EncryptedProxyCredentials, ProxyCredentials, ProxyCredentialsCipher,
};

/// The scheme this adapter writes, stored on every row.
pub const ENCRYPTION_VERSION: i16 = 1;

/// The purpose in every encryption context; the key policy requires it.
const ENCRYPTION_PURPOSE: &str = "agent-browser-proxy";

/// The KMS operations the cipher needs, as a seam tests stand in for.
pub trait KmsCiphertexts: Send + Sync + 'static {
    /// Encrypt `plaintext` under the configured key and `encryption_context`,
    /// returning the ciphertext and the key that produced it.
    fn encrypt(
        &self,
        encryption_context: HashMap<String, String>,
        plaintext: &[u8],
    ) -> impl Future<Output = Result<(Vec<u8>, String), KmsError>> + Send;

    /// Decrypt `ciphertext` with `kms_key_id`; KMS refuses unless
    /// `encryption_context` matches what it was encrypted with.
    fn decrypt(
        &self,
        kms_key_id: &str,
        ciphertext: &[u8],
        encryption_context: HashMap<String, String>,
    ) -> impl Future<Output = Result<Zeroizing<Vec<u8>>, KmsError>> + Send;
}

/// A KMS call failed. Opaque: the detail is in CloudTrail.
#[derive(Debug, thiserror::Error)]
#[error("agent browser proxy kms operation failed")]
pub struct KmsError;

/// Why a sign-in could not be encrypted or decrypted. Says nothing of the
/// plaintext.
#[derive(Debug, thiserror::Error)]
pub enum ProxyCredentialsError {
    /// The KMS call failed, including for a context that doesn't match: a
    /// ciphertext moved to another proxy.
    #[error(transparent)]
    Kms(#[from] KmsError),
    /// The username is longer than the plaintext format holds.
    #[error("agent browser proxy username is too long")]
    UsernameTooLong,
    /// The decrypted bytes are not a username and password.
    #[error("agent browser proxy sign-in plaintext is malformed")]
    MalformedPlaintext,
    /// The row was written by a scheme this build does not know.
    #[error("agent browser proxy sign-in uses unsupported encryption version {0}")]
    UnsupportedVersion(i16),
}

/// [`ProxyCredentialsCipher`] over KMS.
#[derive(Clone)]
pub struct KmsProxyCredentials<Kms> {
    kms: Kms,
}

impl<Kms> KmsProxyCredentials<Kms> {
    /// Encrypt and decrypt through `kms`.
    pub fn new(kms: Kms) -> Self {
        Self { kms }
    }
}

/// The context a proxy's ciphertext is bound to. One constructor, so it is
/// never built two slightly different ways.
fn encryption_context(proxy_id: Uuid) -> HashMap<String, String> {
    HashMap::from([
        ("macro:purpose".to_owned(), ENCRYPTION_PURPOSE.to_owned()),
        ("macro:proxy_id".to_owned(), proxy_id.to_string()),
    ])
}

fn encode(credentials: &ProxyCredentials) -> Result<Zeroizing<Vec<u8>>, ProxyCredentialsError> {
    let username = credentials.username.expose().as_bytes();
    let password = credentials.password.expose().as_bytes();
    let length =
        u16::try_from(username.len()).map_err(|_| ProxyCredentialsError::UsernameTooLong)?;

    // Sized up front, so no reallocation leaves a copy behind.
    let mut plaintext = Zeroizing::new(Vec::with_capacity(2 + username.len() + password.len()));
    plaintext.extend_from_slice(&length.to_be_bytes());
    plaintext.extend_from_slice(username);
    plaintext.extend_from_slice(password);
    Ok(plaintext)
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

impl<Kms> ProxyCredentialsCipher for KmsProxyCredentials<Kms>
where
    Kms: KmsCiphertexts,
{
    type Err = ProxyCredentialsError;

    async fn encrypt(
        &self,
        proxy_id: Uuid,
        credentials: &ProxyCredentials,
    ) -> Result<EncryptedProxyCredentials, Self::Err> {
        let plaintext = encode(credentials)?;
        let (ciphertext, kms_key_id) = self
            .kms
            .encrypt(encryption_context(proxy_id), &plaintext)
            .await?;
        Ok(EncryptedProxyCredentials {
            ciphertext,
            kms_key_id,
            encryption_version: ENCRYPTION_VERSION,
        })
    }

    async fn decrypt(
        &self,
        proxy_id: Uuid,
        encrypted: &EncryptedProxyCredentials,
    ) -> Result<ProxyCredentials, Self::Err> {
        // Checked before the KMS call: a version this build can't read is
        // our bug, not worth a KMS request.
        if encrypted.encryption_version != ENCRYPTION_VERSION {
            return Err(ProxyCredentialsError::UnsupportedVersion(
                encrypted.encryption_version,
            ));
        }
        let plaintext = self
            .kms
            .decrypt(
                &encrypted.kms_key_id,
                &encrypted.ciphertext,
                encryption_context(proxy_id),
            )
            .await?;
        decode(&plaintext)
    }
}

/// [`KmsCiphertexts`] over a real AWS KMS client.
#[derive(Clone)]
pub struct AwsKmsCiphertexts {
    client: aws_sdk_kms::Client,
    kms_key_id: String,
}

impl AwsKmsCiphertexts {
    /// Encrypt under `kms_key_id` (an ARN or alias), and decrypt.
    pub fn new(client: aws_sdk_kms::Client, kms_key_id: String) -> Self {
        Self { client, kms_key_id }
    }
}

impl KmsCiphertexts for AwsKmsCiphertexts {
    async fn encrypt(
        &self,
        encryption_context: HashMap<String, String>,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, String), KmsError> {
        let response = self
            .client
            .encrypt()
            .key_id(&self.kms_key_id)
            .plaintext(Blob::new(plaintext))
            .set_encryption_context(Some(encryption_context))
            .send()
            .await
            .map_err(|_| KmsError)?;
        let ciphertext = response.ciphertext_blob.ok_or(KmsError)?;
        // The response names the key's ARN even when the request used an
        // alias, which is what the row should record.
        let kms_key_id = response.key_id.unwrap_or_else(|| self.kms_key_id.clone());
        Ok((ciphertext.into_inner(), kms_key_id))
    }

    async fn decrypt(
        &self,
        kms_key_id: &str,
        ciphertext: &[u8],
        encryption_context: HashMap<String, String>,
    ) -> Result<Zeroizing<Vec<u8>>, KmsError> {
        let response = self
            .client
            .decrypt()
            // Named, so a blob under some other key this role can use doesn't
            // decrypt here.
            .key_id(kms_key_id)
            .ciphertext_blob(Blob::new(ciphertext))
            .set_encryption_context(Some(encryption_context))
            .send()
            .await
            .map_err(|_| KmsError)?;
        let plaintext = response.plaintext.ok_or(KmsError)?;
        Ok(Zeroizing::new(plaintext.into_inner()))
    }
}
