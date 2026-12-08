//! Key ids, ciphertexts and nonces, typed so a plaintext cannot be bound into
//! a ciphertext column.

use aes_gcm::aead::{AeadCore, OsRng};
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, Postgres, Type};

/// AES-GCM's nonce length.
pub(crate) const NONCE_LENGTH: usize = 12;

type BoxDynError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// The KMS key to encrypt under: a key id, ARN, or alias, from config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KmsKeyId(String);

impl KmsKeyId {
    /// Accepts any non-blank id; KMS itself rejects one that names no key.
    pub fn new(id: String) -> Result<Self, EmptyKmsKeyId> {
        if id.trim().is_empty() {
            return Err(EmptyKmsKeyId);
        }
        Ok(Self(id))
    }

    /// The id as KMS takes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for KmsKeyId {
    type Err = EmptyKmsKeyId;

    fn from_str(id: &str) -> Result<Self, Self::Err> {
        Self::new(id.to_owned())
    }
}

impl std::fmt::Display for KmsKeyId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The key that produced a ciphertext, as recorded in its row's `kms_key_id`.
///
/// KMS answers with the full ARN even when asked by alias; a direct-KMS row
/// records the configured id when the answer named none.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KmsKeyArn(String);

impl KmsKeyArn {
    /// Accepts any non-blank id.
    pub fn new(id: String) -> Result<Self, EmptyKmsKeyId> {
        if id.trim().is_empty() {
            return Err(EmptyKmsKeyId);
        }
        Ok(Self(id))
    }

    /// The recorded id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for KmsKeyArn {
    type Error = EmptyKmsKeyId;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        Self::new(id)
    }
}

impl From<KmsKeyArn> for String {
    fn from(arn: KmsKeyArn) -> Self {
        arn.0
    }
}

impl From<KmsKeyArn> for KmsKeyId {
    fn from(arn: KmsKeyArn) -> Self {
        Self(arn.0)
    }
}

impl std::fmt::Display for KmsKeyArn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Type<Postgres> for KmsKeyArn {
    fn type_info() -> PgTypeInfo {
        <String as Type<Postgres>>::type_info()
    }

    fn compatible(info: &PgTypeInfo) -> bool {
        <String as Type<Postgres>>::compatible(info)
    }
}

impl<'row> Decode<'row, Postgres> for KmsKeyArn {
    fn decode(value: PgValueRef<'row>) -> Result<Self, BoxDynError> {
        let id = <String as Decode<Postgres>>::decode(value)?;
        Ok(Self::new(id)?)
    }
}

impl Encode<'_, Postgres> for KmsKeyArn {
    fn encode_by_ref(
        &self,
        buf: &mut PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, BoxDynError> {
        <&str as Encode<Postgres>>::encode(self.0.as_str(), buf)
    }
}

/// A KMS key id or ARN was blank.
#[derive(Debug, thiserror::Error)]
#[error("kms key id is empty")]
pub struct EmptyKmsKeyId;

/// A blob KMS produced: a direct ciphertext or a wrapped data key.
///
/// Built only by a KMS adapter or decoded from a `bytea` column (or a Codex
/// JSONB envelope, as an array of numbers), so a plaintext cannot be bound
/// where a ciphertext belongs. Use it in queries as
/// `key_ciphertext AS "key_ciphertext: KmsCiphertext"`.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type, serde::Serialize, serde::Deserialize)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct KmsCiphertext(Vec<u8>);

impl KmsCiphertext {
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Arbitrary bytes standing in for a KMS blob, for callers' tests whose
    /// fakes never decrypt. Production code gets one only from KMS or a row.
    #[cfg(any(test, feature = "fake"))]
    #[must_use]
    pub fn for_tests(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// A blob read from storage that keeps it outside a typed column, such as
    /// the IMAP engine's credential documents, handed over as bytes.
    #[must_use]
    pub fn from_stored(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The blob, to bind into its column.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// AES-256-GCM output: the ciphertext followed by its 16-byte tag.
///
/// Built only by [`crate::DataKey::seal`] or decoded from a column, like
/// [`KmsCiphertext`].
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type, serde::Serialize, serde::Deserialize)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct AeadCiphertext(Vec<u8>);

impl AeadCiphertext {
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// A ciphertext read from storage that packs it with other bytes, such
    /// as the WhatsApp store's `version ‖ nonce ‖ ciphertext` values.
    #[must_use]
    pub fn from_stored(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The ciphertext and tag, to bind into its column.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A 96-bit AES-GCM nonce. Decoding a column of any other length fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Nonce([u8; NONCE_LENGTH]);

impl Nonce {
    /// A fresh random nonce. Random 96-bit nonces stay safe for 2^32 seals
    /// under one key.
    pub(crate) fn random() -> Self {
        Self(aes_gcm::Aes256Gcm::generate_nonce(&mut OsRng).into())
    }

    /// A nonce read from storage that packs it with other bytes, such as the
    /// WhatsApp store's values. Fails unless it is exactly 12 bytes.
    pub fn from_stored(bytes: &[u8]) -> Result<Self, std::array::TryFromSliceError> {
        Ok(Self(bytes.try_into()?))
    }

    #[cfg(test)]
    pub(crate) const fn from_bytes(bytes: [u8; NONCE_LENGTH]) -> Self {
        Self(bytes)
    }

    /// The nonce, to bind into its column.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; NONCE_LENGTH] {
        &self.0
    }
}

impl Type<Postgres> for Nonce {
    fn type_info() -> PgTypeInfo {
        <Vec<u8> as Type<Postgres>>::type_info()
    }

    fn compatible(info: &PgTypeInfo) -> bool {
        <Vec<u8> as Type<Postgres>>::compatible(info)
    }
}

impl<'row> Decode<'row, Postgres> for Nonce {
    fn decode(value: PgValueRef<'row>) -> Result<Self, BoxDynError> {
        let bytes = <&[u8] as Decode<Postgres>>::decode(value)?;
        let nonce: [u8; NONCE_LENGTH] = bytes.try_into()?;
        Ok(Self(nonce))
    }
}

impl Encode<'_, Postgres> for Nonce {
    fn encode_by_ref(
        &self,
        buf: &mut PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, BoxDynError> {
        <&[u8] as Encode<Postgres>>::encode(self.0.as_slice(), buf)
    }
}

/// The scheme a row was written with, stored as `encryption_version`
/// (`smallint`; Microsoft grants store an `integer`, converted at their
/// storage edge).
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type, serde::Serialize, serde::Deserialize)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct SchemeVersion(i16);

impl SchemeVersion {
    /// The version stored as `version`.
    #[must_use]
    pub const fn new(version: i16) -> Self {
        Self(version)
    }

    /// The version, to bind into its column.
    #[must_use]
    pub const fn get(self) -> i16 {
        self.0
    }
}
