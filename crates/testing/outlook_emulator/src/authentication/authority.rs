//! A throwaway internal CA for serving the stand-in as the real
//! authentication service is served: CA-signed mTLS, each leaf naming its
//! service as its one URI SAN, so the server authorizes every call by the
//! caller's identity. Generated per run; nothing here is ever written to
//! disk or committed.

use authentication_service_rpc::caller::CallerService;
use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, SanType,
};

/// The identity the stand-in presents: the authentication service's in
/// the `local` environment (`AuthServiceRpcIdentity`'s local value), so
/// callers need no identity override.
pub const STAND_IN_IDENTITY: &str = "spiffe://macro.com/local/authentication-service";

/// The `local` identity of a service that calls the authentication service.
pub fn caller_identity(caller: CallerService) -> String {
    format!("spiffe://macro.com/local/{}", <&str>::from(caller))
}

/// A leaf certificate and its key, as PEM.
#[derive(Clone)]
pub struct Leaf {
    /// The PEM certificate.
    pub certificate_pem: String,
    /// Its PEM (PKCS#8) private key.
    pub private_key_pem: String,
}

impl std::fmt::Debug for Leaf {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Leaf").finish_non_exhaustive()
    }
}

/// A certificate authority generated for one run.
pub struct InternalRpcAuthority {
    issuer: Issuer<'static, KeyPair>,
    certificate_pem: String,
}

impl InternalRpcAuthority {
    /// A new CA with a fresh key.
    pub fn generate() -> Result<Self, rcgen::Error> {
        let mut params = CertificateParams::new(Vec::<String>::new())?;
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let key = KeyPair::generate()?;
        let certificate_pem = params.self_signed(&key)?.pem();
        Ok(Self {
            issuer: Issuer::new(params, key),
            certificate_pem,
        })
    }

    /// The CA bundle every party trusts: this CA's certificate.
    pub fn ca_bundle_pem(&self) -> &str {
        &self.certificate_pem
    }

    /// A leaf naming `identity`, for both server and client use.
    pub fn issue(&self, identity: &str) -> Result<Leaf, rcgen::Error> {
        let mut params = CertificateParams::new(Vec::<String>::new())?;
        params
            .subject_alt_names
            .push(SanType::URI(identity.try_into()?));
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let key = KeyPair::generate()?;
        Ok(Leaf {
            certificate_pem: params.signed_by(&key, &self.issuer)?.pem(),
            private_key_pem: key.serialize_pem(),
        })
    }

    /// The stand-in's own leaf.
    pub fn stand_in(&self) -> Result<Leaf, rcgen::Error> {
        self.issue(STAND_IN_IDENTITY)
    }

    /// The leaf of `caller`.
    pub fn caller(&self, caller: CallerService) -> Result<Leaf, rcgen::Error> {
        self.issue(&caller_identity(caller))
    }
}
