//! mTLS under a private certificate authority, for services inside Macro's
//! network: every service holds a leaf certificate its environment's CA
//! issued, and trusts the CA bundle (one root, or old and new while the CA
//! rotates). A leaf is re-issued under the same CA at any time without the
//! peers changing anything. Firecracker hosts use pinned self-signed
//! certificates instead (`pinned_tls`).
//!
//! The server requires a client certificate that chains to the bundle. The
//! client checks that the server's certificate chains to the bundle and
//! names the service it means to reach as a URI SAN (its identity, e.g.
//! `spiffe://macro.com/prd/authentication-service`), not the URL's host:
//! callers dial a load balancer's name, which no leaf carries. Leaves are
//! issued for both server and client use.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::verify_server_cert_signed_by_trust_anchor;
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::{ParsedCertificate, WebPkiClientVerifier};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, RootCertStore, ServerConfig,
    SignatureScheme,
};

#[cfg(test)]
mod test;

/// Why CA-signed credentials cannot make a TLS configuration.
#[derive(Debug, thiserror::Error)]
pub enum InvalidCaCredentials {
    /// Our own certificate chain does not parse.
    #[error("own certificate: {0}")]
    OwnCertificate(#[source] rustls::pki_types::pem::Error),
    /// Our own certificate PEM holds no certificate.
    #[error("own certificate PEM holds no certificate")]
    NoCertificate,
    /// Our private key does not parse.
    #[error("private key: {0}")]
    Key(#[source] rustls::pki_types::pem::Error),
    /// The CA bundle does not parse.
    #[error("CA bundle: {0}")]
    CaBundle(#[source] rustls::pki_types::pem::Error),
    /// The CA bundle holds no certificate: nothing could be trusted.
    #[error("the CA bundle holds no certificate")]
    NoCa,
    /// A CA certificate is not a usable trust anchor.
    #[error("CA certificate: {0}")]
    CaCertificate(#[source] rustls::Error),
    /// The client certificate verifier could not be built.
    #[error("client verifier: {0}")]
    Verifier(#[from] rustls::server::VerifierBuilderError),
    /// rustls refused the configuration.
    #[error("TLS configuration: {0}")]
    Rustls(#[from] rustls::Error),
}

fn own_identity(
    chain_pem: &str,
    key_pem: &str,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), InvalidCaCredentials> {
    let chain = CertificateDer::pem_slice_iter(chain_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(InvalidCaCredentials::OwnCertificate)?;
    if chain.is_empty() {
        return Err(InvalidCaCredentials::NoCertificate);
    }
    let key =
        PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).map_err(InvalidCaCredentials::Key)?;
    Ok((chain, key))
}

fn roots(ca_bundle_pem: &str) -> Result<RootCertStore, InvalidCaCredentials> {
    let mut roots = RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(ca_bundle_pem.as_bytes()) {
        let certificate = certificate.map_err(InvalidCaCredentials::CaBundle)?;
        roots
            .add(certificate)
            .map_err(InvalidCaCredentials::CaCertificate)?;
    }
    if roots.is_empty() {
        return Err(InvalidCaCredentials::NoCa);
    }
    Ok(roots)
}

/// The URI SANs of a DER certificate; none when it does not parse.
pub(crate) fn uri_names(certificate: &[u8]) -> Vec<String> {
    let Ok((_, certificate)) = x509_parser::parse_x509_certificate(certificate) else {
        return Vec::new();
    };
    let Ok(Some(names)) = certificate.subject_alternative_name() else {
        return Vec::new();
    };
    names
        .value
        .general_names
        .iter()
        .filter_map(|name| match name {
            x509_parser::extensions::GeneralName::URI(uri) => Some((*uri).to_owned()),
            _ => None,
        })
        .collect()
}

/// A client presenting `chain_pem` with `key_pem`, trusting a server whose
/// certificate chains to `ca_bundle_pem` and carries `server_identity` as a
/// URI SAN. ALPN offers h2.
pub fn client_config(
    ca_bundle_pem: &str,
    chain_pem: &str,
    key_pem: &str,
    server_identity: &str,
) -> Result<ClientConfig, InvalidCaCredentials> {
    let (chain, key) = own_identity(chain_pem, key_pem)?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = ServerIdentity {
        roots: roots(ca_bundle_pem)?,
        identity: server_identity.to_owned(),
        algorithms: provider.signature_verification_algorithms,
    };
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_client_auth_cert(chain, key)?;
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok(config)
}

/// A server presenting `chain_pem` with `key_pem`, accepting only clients
/// whose certificate chains to `ca_bundle_pem`. ALPN offers h2.
pub fn server_config(
    ca_bundle_pem: &str,
    chain_pem: &str,
    key_pem: &str,
) -> Result<ServerConfig, InvalidCaCredentials> {
    let (chain, key) = own_identity(chain_pem, key_pem)?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(
        Arc::new(roots(ca_bundle_pem)?),
        provider.clone(),
    )
    .build()?;
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(verifier)
        .with_single_cert(chain, key)?;
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok(config)
}

/// Trusts a server leaf that chains to `roots` (validity, key usage,
/// signatures: webpki) and names `identity` as a URI SAN.
#[derive(Debug)]
struct ServerIdentity {
    roots: RootCertStore,
    identity: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for ServerIdentity {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let parsed = ParsedCertificate::try_from(end_entity)?;
        verify_server_cert_signed_by_trust_anchor(
            &parsed,
            &self.roots,
            intermediates,
            now,
            self.algorithms.all,
        )?;
        if uri_names(end_entity.as_ref()).contains(&self.identity) {
            return Ok(ServerCertVerified::assertion());
        }
        Err(rustls::Error::InvalidCertificate(
            CertificateError::NotValidForName,
        ))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, signature, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, signature, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
