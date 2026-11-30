//! The provider's deployment settings, built from three required values.
use super::signer::{KmsKeyId, KmsKeyIdError};

/// A complete OpenBao provider configuration.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenBaoSettings<'a> {
    /// The vault's origin.
    pub address: &'a str,
    /// `iss` of the login JWTs, which each JWT mount binds.
    pub issuer: &'a str,
    /// The KMS key that signs them.
    pub key: KmsKeyId,
}

/// Refuses a key reference this environment does not accept.
/// `allow_alias` is true only for local stacks.
pub fn openbao_settings<'a>(
    address: &'a str,
    issuer: &'a str,
    key_id: &str,
    allow_alias: bool,
) -> Result<OpenBaoSettings<'a>, KmsKeyIdError> {
    Ok(OpenBaoSettings {
        address,
        issuer,
        key: KmsKeyId::parse(key_id, allow_alias)?,
    })
}

#[cfg(test)]
mod test;
