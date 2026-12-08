//! In-memory certificate issuance for internal RPC test scenarios.

use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, SanType,
};

use crate::tls::InternalRpcCredentials;

/// A fresh internal CA for one test scenario.
pub struct InternalRpcAuthority {
    issuer: Issuer<'static, KeyPair>,
    certificate_pem: String,
}

impl InternalRpcAuthority {
    /// Generate a CA with a new key.
    pub fn generate() -> Result<Self, rcgen::Error> {
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let key = KeyPair::generate()?;
        let certificate_pem = params.self_signed(&key)?.pem();
        Ok(Self {
            issuer: Issuer::new(params, key),
            certificate_pem,
        })
    }

    /// The PEM trust bundle used by the scenario, containing this CA only.
    pub fn ca_bundle_pem(&self) -> &str {
        &self.certificate_pem
    }

    /// Issue a client and server leaf with `identity` as its only URI SAN.
    pub fn issue(&self, identity: &str) -> Result<InternalRpcCredentials, rcgen::Error> {
        let mut params = CertificateParams::default();
        params
            .subject_alt_names
            .push(SanType::URI(identity.try_into()?));
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let key = KeyPair::generate()?;
        Ok(InternalRpcCredentials {
            certificate_pem: params.signed_by(&key, &self.issuer)?.pem(),
            private_key_pem: key.serialize_pem().into(),
            ca_bundle_pem: self.certificate_pem.clone(),
        })
    }
}
