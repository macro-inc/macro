//! [`Kms`] over AWS KMS.
//!
//! Plain `aws_sdk_kms`, so it also works against KMS-compatible servers
//! (LocalStack, `services/kms_gateway`).

use aws_sdk_kms::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_kms::primitives::Blob;
use aws_sdk_kms::types::{DataKeySpec, MessageType, SigningAlgorithmSpec};
use tracing::Span;

use crate::context::EncryptionContext;
use crate::data_key::DataKey;
use crate::error::KmsError;
use crate::kms::{GeneratedDataKey, Kms};
use crate::secret::Plaintext;
use crate::types::{KmsCiphertext, KmsKeyArn, KmsKeyId};

/// [`Kms`] over an AWS KMS client.
#[derive(Clone)]
pub struct AwsKms {
    client: aws_sdk_kms::Client,
}

impl AwsKms {
    /// Calls KMS with `config` (the `macro_aws_config` one, an
    /// `aws_types::SdkConfig`), so composition roots never name `aws_sdk_kms`
    /// themselves.
    #[must_use]
    pub fn new(config: &aws_types::SdkConfig) -> Self {
        Self {
            client: aws_sdk_kms::Client::new(config),
        }
    }
}

impl AwsKms {
    /// The public half of the asymmetric key `key` (SubjectPublicKeyInfo
    /// DER) and the key's bare id, for a signing key (`kms:GetPublicKey`).
    #[tracing::instrument(name = "kms.public_key", skip_all, fields(kms.key_id = key.as_str()), err)]
    pub async fn public_key(&self, key: &KmsKeyId) -> Result<(Vec<u8>, String), KmsError> {
        let response = self
            .client
            .get_public_key()
            .key_id(key.as_str())
            .send()
            .await
            .map_err(|error| from_sdk(&error))?;
        let der = response.public_key.ok_or(KmsError::refused())?.into_inner();
        // The bare key id, also when configured by alias or ARN.
        let id = response
            .key_id
            .as_deref()
            .and_then(|arn| arn.rsplit('/').next())
            .unwrap_or(key.as_str())
            .to_owned();
        Ok((der, id))
    }

    /// `kms:Sign` of a SHA-256 `digest` with the ECC_NIST_P256 key `key`
    /// (ECDSA_SHA_256): the DER signature. The key never leaves KMS.
    #[tracing::instrument(name = "kms.sign", skip_all, fields(kms.key_id = key.as_str(), kms.outcome = tracing::field::Empty), err)]
    pub async fn sign_digest(&self, key: &KmsKeyId, digest: &[u8]) -> Result<Vec<u8>, KmsError> {
        let result = async {
            let response = self
                .client
                .sign()
                .key_id(key.as_str())
                .message(Blob::new(digest))
                .message_type(MessageType::Digest)
                .signing_algorithm(SigningAlgorithmSpec::EcdsaSha256)
                .send()
                .await
                .map_err(|error| from_sdk(&error))?;
            Ok(response.signature.ok_or(KmsError::refused())?.into_inner())
        }
        .await;
        record_outcome(&result);
        result
    }
}

#[async_trait::async_trait]
impl Kms for AwsKms {
    #[tracing::instrument(
        name = "kms.encrypt",
        skip_all,
        fields(
            kms.purpose = context.purpose().as_str(),
            kms.key_id = key.as_str(),
            kms.outcome = tracing::field::Empty,
        ),
        err,
    )]
    async fn encrypt(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<(KmsCiphertext, KmsKeyArn), KmsError> {
        let result = async {
            let response = self
                .client
                .encrypt()
                .key_id(key.as_str())
                .plaintext(Blob::new(plaintext.expose()))
                .set_encryption_context(Some(context.kms_map()))
                .send()
                .await
                .map_err(|error| from_sdk(&error))?;
            let ciphertext = response.ciphertext_blob.ok_or(KmsError::refused())?;
            // The response names the full ARN even when the request used an
            // alias, which is what a row should record; the configured id is
            // recorded when it names none.
            let recorded = response.key_id.unwrap_or_else(|| key.as_str().to_owned());
            let recorded = KmsKeyArn::new(recorded).map_err(|_| KmsError::refused())?;
            Ok((KmsCiphertext::new(ciphertext.into_inner()), recorded))
        }
        .await;
        record_outcome(&result);
        result
    }

    #[tracing::instrument(
        name = "kms.decrypt",
        skip_all,
        fields(
            kms.purpose = context.purpose().as_str(),
            kms.key_id = key.as_str(),
            kms.outcome = tracing::field::Empty,
        ),
        err,
    )]
    async fn decrypt(
        &self,
        key: &KmsKeyId,
        ciphertext: &KmsCiphertext,
        context: &EncryptionContext,
    ) -> Result<Plaintext, KmsError> {
        let result = async {
            let response = self
                .client
                .decrypt()
                .key_id(key.as_str())
                .ciphertext_blob(Blob::new(ciphertext.as_bytes()))
                .set_encryption_context(Some(context.kms_map()))
                .send()
                .await
                .map_err(|error| from_sdk(&error))?;
            let plaintext = response.plaintext.ok_or(KmsError::refused())?;
            Ok(Plaintext::new(plaintext.into_inner()))
        }
        .await;
        record_outcome(&result);
        result
    }

    #[tracing::instrument(
        name = "kms.generate_data_key",
        skip_all,
        fields(
            kms.purpose = context.purpose().as_str(),
            kms.key_id = key.as_str(),
            kms.outcome = tracing::field::Empty,
        ),
        err,
    )]
    async fn generate_data_key(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
    ) -> Result<GeneratedDataKey, KmsError> {
        let result = async {
            let response = self
                .client
                .generate_data_key()
                .key_id(key.as_str())
                .key_spec(DataKeySpec::Aes256)
                .set_encryption_context(Some(context.kms_map()))
                .send()
                .await
                .map_err(|error| from_sdk(&error))?;
            let plaintext =
                Plaintext::new(response.plaintext.ok_or(KmsError::refused())?.into_inner());
            let ciphertext = response.ciphertext_blob.ok_or(KmsError::refused())?;
            let recorded = response.key_id.ok_or(KmsError::refused())?;
            Ok(GeneratedDataKey {
                plaintext: DataKey::from_bytes(plaintext.expose())
                    .map_err(|_| KmsError::refused())?,
                ciphertext: KmsCiphertext::new(ciphertext.into_inner()),
                kms_key_id: KmsKeyArn::new(recorded).map_err(|_| KmsError::refused())?,
            })
        }
        .await;
        record_outcome(&result);
        result
    }
}

/// Classifies an AWS SDK failure: throttling, KMS-side outages and transport
/// failures are retryable. Ciphertext rejection is tracked separately from
/// other refusals.
fn from_sdk<Error, Response>(error: &SdkError<Error, Response>) -> KmsError
where
    Error: ProvideErrorMetadata,
{
    match error {
        SdkError::ServiceError(service) => match service.err().code() {
            Some(
                "ThrottlingException"
                | "KMSInternalException"
                | "DependencyTimeoutException"
                | "KeyUnavailableException",
            ) => KmsError::unavailable(),
            Some("InvalidCiphertextException") => KmsError::invalid_ciphertext(),
            _ => KmsError::refused(),
        },
        _ => KmsError::unavailable(),
    }
}

fn record_outcome<Value>(result: &Result<Value, KmsError>) {
    let outcome = match result {
        Ok(_) => "ok",
        Err(error) if error.is_retryable() => "unavailable",
        Err(_) => "refused",
    };
    Span::current().record("kms.outcome", outcome);
}
