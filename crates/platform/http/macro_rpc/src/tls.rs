//! mTLS under a private certificate authority, for services inside Macro's
//! network: every service holds a leaf certificate its environment's CA
//! issued, and trusts the CA bundle (one root, or old and new while the CA
//! rotates). A leaf is re-issued under the same CA at any time without the
//! peers changing anything. Firecracker hosts use pinned self-signed
//! certificates instead (`pinned_tls`).
//!
//! The server requires a client certificate that chains to the bundle. The
//! client checks that the server's certificate chains to the bundle and is
//! valid for the URL's host.

use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{ClientConfig, RootCertStore, ServerConfig};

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

/// A client presenting `chain_pem` with `key_pem`, trusting a server whose
/// certificate chains to `ca_bundle_pem` and is valid for the URL's host.
/// ALPN offers h2.
pub fn client_config(
    ca_bundle_pem: &str,
    chain_pem: &str,
    key_pem: &str,
) -> Result<ClientConfig, InvalidCaCredentials> {
    let (chain, key) = own_identity(chain_pem, key_pem)?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots(ca_bundle_pem)?)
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
