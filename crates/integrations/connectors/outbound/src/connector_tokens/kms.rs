//! [`KmsSigner`]: connector tokens signed by an asymmetric KMS key.

use aws_sdk_kms::error::DisplayErrorContext;
use aws_sdk_kms::primitives::Blob;
use aws_sdk_kms::types::{MessageType, SigningAlgorithmSpec};
use connector_token::{SignError, Signer, der_signature_to_raw};
use rootcause::Report;
use tracing::field::Empty;

#[cfg(test)]
mod test;

/// Signs with an asymmetric KMS key (`ECC_NIST_P256`, `Sign` with
/// `ECDSA_SHA_256` over the raw signing input, the DER answer converted with
/// [`der_signature_to_raw`]), so the private key never leaves KMS and every
/// mint is a CloudTrail event.
///
/// The `kid` is the key's bare KMS key id: the connector service trusts the
/// key's public half under exactly that id, so an alias or ARN is refused.
pub(crate) struct KmsSigner {
    client: aws_sdk_kms::Client,
    key_id: String,
}

impl KmsSigner {
    /// The signer for the KMS key `key_id` (a key id such as
    /// `1234abcd-12ab-34cd-56ef-1234567890ab` or `mrk-…`, never an alias or
    /// ARN), which is also the `kid`.
    pub(crate) fn new(client: aws_sdk_kms::Client, key_id: &str) -> Result<Self, Report> {
        let key_id = key_id.trim();
        if !is_bare_key_id(key_id) {
            return Err(rootcause::report!(
                "CONNECTOR_TOKEN_KMS_KEY_ID must be a bare KMS key id (not an alias or ARN), got {key_id:?}"
            ));
        }
        Ok(Self {
            client,
            key_id: key_id.to_owned(),
        })
    }
}

impl std::fmt::Debug for KmsSigner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("KmsSigner")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl Signer for KmsSigner {
    fn kid(&self) -> &str {
        &self.key_id
    }

    #[tracing::instrument(
        name = "connector_token.kms_sign",
        skip_all,
        fields(kms.key_id = %self.key_id, kms.outcome = Empty),
        err
    )]
    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError> {
        let result = async {
            let response = self
                .client
                .sign()
                .key_id(&self.key_id)
                .message(Blob::new(signing_input))
                .message_type(MessageType::Raw)
                .signing_algorithm(SigningAlgorithmSpec::EcdsaSha256)
                .send()
                .await
                .map_err(|error| {
                    SignError::Internal(rootcause::report!(
                        "KMS Sign failed: {}",
                        DisplayErrorContext(&error)
                    ))
                })?;
            let der = response.signature.ok_or_else(|| {
                SignError::Internal(rootcause::report!("KMS Sign answered no signature"))
            })?;
            der_signature_to_raw(der.as_ref())
        }
        .await;
        tracing::Span::current().record(
            "kms.outcome",
            if result.is_ok() { "signed" } else { "failed" },
        );
        result
    }
}

/// A KMS key id: a UUID (`1234abcd-12ab-34cd-56ef-1234567890ab`) or a
/// multi-Region key id (`mrk-` and 32 hex digits). Not an alias or ARN.
fn is_bare_key_id(key_id: &str) -> bool {
    let hex = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_hexdigit());
    if let Some(rest) = key_id.strip_prefix("mrk-") {
        return rest.len() == 32 && hex(rest);
    }
    let parts: Vec<&str> = key_id.split('-').collect();
    parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|part| hex(part))
}
