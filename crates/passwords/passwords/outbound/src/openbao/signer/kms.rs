use super::{JwtSigner, SignError, der_to_raw};
use async_trait::async_trait;
// OpenBao JWT signing uses an asymmetric KMS key and never encrypts stored secrets.
// ast-grep-ignore: kms-only-through-macro-kms
use aws_sdk_kms::{
    Client,
    error::ProvideErrorMetadata,
    primitives::Blob,
    types::{MessageType, SigningAlgorithmSpec},
};
use sha2::{Digest, Sha256};
use std::time::Duration;

// Leave time for the OpenBao login within the JWT's 60-second lifetime.
const SIGN_TIMEOUT: Duration = Duration::from_secs(15);

/// A KMS key reference: a key ARN, or (local stacks only) an alias name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KmsKeyId(String);

/// Why a configured key reference was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KmsKeyIdError {
    /// Not a KMS key ARN (`arn:aws:kms:<region>:<account>:key/<id>`).
    #[error("PASSWORDS_JWT_KMS_KEY_ID must be a KMS key ARN")]
    NotKeyArn,
    /// The ARN must name a key in the KMS client's region.
    #[error("PASSWORDS_JWT_KMS_KEY_ID region must match the KMS client region")]
    RegionMismatch,
}

impl KmsKeyId {
    /// Accepts a key ARN anywhere. An `alias/...` name is accepted only when
    /// `allow_alias` is set (local stacks, whose LocalStack key id changes
    /// every run); deployed services must name the key itself.
    pub fn parse(value: &str, allow_alias: bool) -> Result<Self, KmsKeyIdError> {
        let key_arn = lazy_regex::regex_is_match!(
            r"^arn:aws:kms:[a-z0-9-]+:[0-9]{12}:key/[A-Za-z0-9-]+$",
            value
        );
        let alias = allow_alias && lazy_regex::regex_is_match!(r"^alias/[A-Za-z0-9/_-]+$", value);
        if key_arn || alias {
            Ok(Self(value.to_owned()))
        } else {
            Err(KmsKeyIdError::NotKeyArn)
        }
    }

    /// The value passed to KMS as `KeyId`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Signs through an asymmetric `ECC_NIST_P256` KMS key with `ECDSA_SHA_256`.
/// The digest is computed locally and only those 32 bytes reach KMS.
pub struct KmsJwtSigner {
    client: Client,
    key: KmsKeyId,
}

impl KmsJwtSigner {
    /// Create a signer with the shared AWS SDK configuration.
    pub fn from_aws_config(
        config: &aws_types::SdkConfig,
        key: KmsKeyId,
    ) -> Result<Self, KmsKeyIdError> {
        Self::new(Client::new(config), key)
    }

    /// A signer for `key` through `client`, rejecting ARNs in a different region.
    pub(super) fn new(client: Client, key: KmsKeyId) -> Result<Self, KmsKeyIdError> {
        if let Some(region) = key.as_str().split(':').nth(3)
            && client.config().region().map(|region| region.as_ref()) != Some(region)
        {
            return Err(KmsKeyIdError::RegionMismatch);
        }
        Ok(Self { client, key })
    }
}

#[async_trait]
impl JwtSigner for KmsJwtSigner {
    fn kind(&self) -> &'static str {
        "kms"
    }

    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError> {
        let digest = Sha256::digest(signing_input);
        let request = self
            .client
            .sign()
            .key_id(self.key.as_str())
            .message(Blob::new(digest.to_vec()))
            .message_type(MessageType::Digest)
            .signing_algorithm(SigningAlgorithmSpec::EcdsaSha256)
            .send();
        let response = tokio::time::timeout(SIGN_TIMEOUT, request)
            .await
            .map_err(|_| {
                tracing::warn!("KMS timed out signing the OpenBao login JWT");
                SignError::Unavailable
            })?
            .map_err(|error| {
                tracing::warn!(
                    code = error.code(),
                    "KMS refused to sign the OpenBao login JWT"
                );
                SignError::Unavailable
            })?;
        let signature = response.signature().ok_or(SignError::InvalidSignature)?;
        der_to_raw(signature.as_ref())
    }

    #[tracing::instrument(
        skip_all,
        err,
        name = "passwords.jwt.public_key",
        fields(signer = "kms")
    )]
    async fn public_key_der(&self) -> Result<Vec<u8>, SignError> {
        let response = self
            .client
            .get_public_key()
            .key_id(self.key.as_str())
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(
                    code = error.code(),
                    "KMS refused the OpenBao login JWT public key"
                );
                SignError::Unavailable
            })?;
        let public_key = response.public_key().ok_or(SignError::InvalidKey)?;
        Ok(public_key.as_ref().to_vec())
    }
}
