//! The key Macro signs its client assertions and DPoP proofs with, behind
//! [`Signer`]: a non-exportable KMS key (ECC_NIST_P256, SIGN_VERIFY) in
//! deployed environments, a PEM file's key ([`LocalSigner`]) on a local
//! stack.

use aws_sdk_kms::primitives::Blob;
use aws_sdk_kms::types::{MessageType, SigningAlgorithmSpec};
use connector_client::jose::Jwk;
use connector_client::{LocalSigner, SignError, Signer, der_signature_to_raw};
use p256::pkcs8::DecodePublicKey as _;
use rootcause::Report;
use sha2::{Digest as _, Sha256};
use std::sync::Arc;

/// Where the signing key is.
#[derive(Clone)]
pub enum SigningKey {
    /// A KMS key, by id or ARN; its `kid` is the bare key id.
    Kms {
        /// The key id or ARN.
        key_id: String,
    },
    /// A P-256 PKCS#8 PEM, local stacks only.
    Pem {
        /// The `kid` the connector pins its public half under.
        kid: String,
        /// The PEM.
        pem: String,
    },
}

impl std::fmt::Debug for SigningKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kms { key_id } => formatter
                .debug_struct("Kms")
                .field("key_id", key_id)
                .finish(),
            Self::Pem { kid, .. } => formatter
                .debug_struct("Pem")
                .field("kid", kid)
                .finish_non_exhaustive(),
        }
    }
}

/// The signer for `key`. A KMS key's public half is read once, here.
pub async fn signer(key: SigningKey) -> Result<Arc<dyn Signer>, Report> {
    match key {
        SigningKey::Kms { key_id } => {
            let config = macro_aws_config::get_macro_aws_config().await;
            let signer = KmsSigner::new(aws_sdk_kms::Client::new(&config), key_id).await?;
            Ok(Arc::new(signer))
        }
        SigningKey::Pem { kid, pem } => LocalSigner::from_pkcs8_pem(kid, &pem)
            .map(|signer| Arc::new(signer) as Arc<dyn Signer>)
            .map_err(|error| Report::new(error).into_dynamic()),
    }
}

/// A KMS key that signs with ECDSA_SHA_256 over the digest it is sent; the
/// key never leaves KMS.
pub struct KmsSigner {
    client: aws_sdk_kms::Client,
    key_id: String,
    kid: String,
    jwk: Jwk,
}

impl KmsSigner {
    /// The signer over `key_id`, its public half read from KMS.
    pub async fn new(client: aws_sdk_kms::Client, key_id: String) -> Result<Self, Report> {
        let answer = client
            .get_public_key()
            .key_id(&key_id)
            .send()
            .await
            .map_err(|error| {
                rootcause::report!("could not read the signing key's public half: {error}")
            })?;
        let der = answer
            .public_key()
            .ok_or_else(|| rootcause::report!("KMS returned no public key"))?;
        let public = p256::PublicKey::from_public_key_der(der.as_ref())
            .map_err(|_| rootcause::report!("the signing key is not a P-256 key"))?;
        // The bare key id, also when configured by ARN.
        let kid = answer
            .key_id()
            .unwrap_or(&key_id)
            .rsplit('/')
            .next()
            .unwrap_or(&key_id)
            .to_owned();
        let jwk = Jwk::from_public_key(&public).with_kid(kid.clone());
        Ok(Self {
            client,
            key_id,
            kid,
            jwk,
        })
    }
}

#[async_trait::async_trait]
impl Signer for KmsSigner {
    fn kid(&self) -> &str {
        &self.kid
    }

    fn public_jwk(&self) -> &Jwk {
        &self.jwk
    }

    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError> {
        let digest = Sha256::digest(signing_input);
        let answer = self
            .client
            .sign()
            .key_id(&self.key_id)
            .message(Blob::new(digest.to_vec()))
            .message_type(MessageType::Digest)
            .signing_algorithm(SigningAlgorithmSpec::EcdsaSha256)
            .send()
            .await
            .map_err(|error| SignError::Failed(format!("KMS Sign failed: {error}")))?;
        let der = answer
            .signature()
            .ok_or_else(|| SignError::Failed("KMS returned no signature".into()))?;
        der_signature_to_raw(der.as_ref())
    }
}
