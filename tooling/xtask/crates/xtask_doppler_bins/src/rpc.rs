use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use guppy::graph::{BuildTargetId, PackageGraph};
use rustls::client::verify_server_cert_signed_by_trust_anchor;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::{ParsedCertificate, WebPkiClientVerifier};
use rustls::{RootCertStore, sign::CertifiedKey};
use x509_parser::extensions::GeneralName;

use crate::ServicesConfig;

const THIRTY_DAYS_SECONDS: u64 = 30 * 24 * 60 * 60;

/// Validate RPC credentials even for packages without a config binary.
/// A direct RPC dependency marks a service as the owner of TLS credentials.
pub(super) async fn validate_configs(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
) -> Result<()> {
    // An empty diff means the job couldn't find the merge base. Validate
    // everything in that case, and when a shared input may change any service.
    let workspace = graph.workspace();
    let root = workspace.root().as_std_path();
    let check_all = changed.is_empty()
        || changed.iter().any(|file| {
            file.file_name()
                .is_some_and(|name| name == "Cargo.toml" || name == "Cargo.lock")
                || file == &root.join(crate::SERVICES_CONFIG)
                || file.starts_with(root.join("infra/stacks/internal-pki"))
                || file.starts_with(root.join("tooling/xtask"))
                || file == &root.join(".github/workflows/code_check_cloud_storage.yml")
        });
    for (identity, project) in rpc_services(graph, changed, services, check_all) {
        for environment in ["dev", "prd"] {
            validate_config(&project, environment, &identity)
                .await
                .with_context(|| {
                    format!("validating RPC credentials for {identity} in {project}/{environment}")
                })?;
        }
    }
    Ok(())
}

fn rpc_services(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
    check_all: bool,
) -> BTreeMap<String, String> {
    let workspace = graph.workspace();
    let mut result = BTreeMap::new();

    // Seed from the deployment inventory. Local-only binaries do not have a
    // deployed service identity or a Doppler project.
    for (service, config) in &services.services {
        if config.bootstrap_pending.is_some() {
            continue;
        }
        for package in workspace.iter() {
            if !package.build_targets().any(|target| {
                matches!(target.id(), BuildTargetId::Binary(name) if
                    config.deploy_binaries.iter().chain(&config.deploy_lambdas).any(|binary| binary == name))
            }) {
                continue;
            }
            if !check_all
                && !changed.iter().any(|path| {
                    package
                        .manifest_path()
                        .parent()
                        .is_some_and(|dir| path.starts_with(dir.as_std_path()))
                })
            {
                continue;
            }
            if package.direct_links().any(|link| {
                let dependency = link.to();
                // The Firecracker host transport uses pinned credentials
                // provisioned outside Doppler. macro_rpc is its transport.
                link.normal().is_present()
                    && dependency.in_workspace()
                    && dependency.name().ends_with("_rpc")
                    && !matches!(dependency.name(), "macro_rpc" | "firecracker_host_rpc")
            }) {
                let (identity, project) = match package.name() {
                    "document_storage_service" => {
                        ("document-storage-service", "cloud-storage-service")
                    }
                    "slack_import_worker" => ("slack-import-worker", "slack-import-worker"),
                    _ => (service.as_str(), service.as_str()),
                };
                result.insert(identity.to_owned(), project.to_owned());
            }
        }
    }
    result
}

async fn validate_config(project: &str, environment: &str, identity: &str) -> Result<()> {
    let config = doppler_config::DopplerConfig::builder()
        .token_from_env("DOPPLER_TOKEN")
        .project(project)
        .config(environment)
        .build()
        .context("configuring Doppler client")?;
    // Doppler errors can contain the response body. Keep it out of CI logs.
    let secrets = config
        .load_raw()
        .await
        .map_err(|_| anyhow::anyhow!("could not read Doppler config"))?;
    let read = |name: &str| {
        secrets
            .get(name)
            .filter(|value| !value.trim().is_empty())
            .with_context(|| format!("missing {name}"))
    };
    validate_certificate(
        read("INTERNAL_RPC_CERTIFICATE")?,
        read("INTERNAL_RPC_PRIVATE_KEY")?,
        read("INTERNAL_RPC_CA_BUNDLE")?,
        &format!("spiffe://macro.com/{environment}/{identity}"),
        UnixTime::now(),
    )
}

pub(super) fn validate_certificate(
    certificate: &str,
    key: &str,
    ca_bundle: &str,
    identity: &str,
    now: UnixTime,
) -> Result<()> {
    let chain = CertificateDer::pem_slice_iter(certificate.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .context("invalid RPC certificate PEM")?;
    let (leaf, intermediates) = chain
        .split_first()
        .context("missing RPC leaf certificate")?;
    let (_, parsed) = x509_parser::parse_x509_certificate(leaf.as_ref())
        .map_err(|_| anyhow::anyhow!("invalid RPC leaf certificate"))?;
    let san = parsed
        .subject_alternative_name()
        .map_err(|_| anyhow::anyhow!("invalid RPC subject alternative name extension"))?
        .context("missing RPC subject alternative name extension")?;
    let mut uri_names = san
        .value
        .general_names
        .iter()
        .filter_map(|name| match name {
            GeneralName::URI(uri) => Some(*uri),
            _ => None,
        });
    ensure!(
        uri_names.next() == Some(identity) && uri_names.next().is_none(),
        "RPC certificate must have exactly one URI SAN, {identity}"
    );
    let expires_at = u64::try_from(parsed.validity().not_after.timestamp())
        .context("RPC certificate expiry predates the Unix epoch")?;
    ensure!(
        expires_at.saturating_sub(now.as_secs()) > THIRTY_DAYS_SECONDS,
        "RPC certificate expires within 30 days"
    );
    let usage = parsed
        .extended_key_usage()
        .map_err(|_| anyhow::anyhow!("invalid RPC extended key usage extension"))?
        .context("missing RPC extended key usage extension")?;
    ensure!(
        usage.value.client_auth && usage.value.server_auth,
        "RPC certificate must allow TLS client and server authentication"
    );

    let mut roots = RootCertStore::empty();
    for der in CertificateDer::pem_slice_iter(ca_bundle.as_bytes()) {
        roots
            .add(der.context("invalid RPC CA bundle PEM")?)
            .context("invalid RPC CA certificate")?;
    }
    let roots = Arc::new(roots);
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(roots.clone(), provider.clone())
        .build()
        .context("invalid RPC trust roots")?;
    verifier
        .verify_client_cert(leaf, intermediates, now)
        .context("verifying RPC client certificate chain")?;
    verify_server_cert_signed_by_trust_anchor(
        &ParsedCertificate::try_from(leaf)?,
        &roots,
        intermediates,
        now,
        provider.signature_verification_algorithms.all,
    )
    .context("verifying RPC server certificate chain")?;

    // Drop the PEM parser error so malformed private key text cannot reach CI logs.
    let key = PrivateKeyDer::from_pem_slice(key.as_bytes())
        .map_err(|_| anyhow::anyhow!("invalid RPC private key PEM"))?;
    CertifiedKey::from_der(chain, key, &provider)
        .context("RPC private key does not match the certificate")?;
    Ok(())
}
