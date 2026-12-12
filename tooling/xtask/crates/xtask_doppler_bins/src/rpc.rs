use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use guppy::PackageId;
use guppy::graph::cargo::{CargoOptions, CargoSet};
use guppy::graph::feature::StandardFeatures;
use guppy::graph::{BuildTargetId, DependencyDirection, PackageGraph, PackageSet};
use proc_macro2::{TokenStream, TokenTree};
use rustls::client::verify_server_cert_signed_by_trust_anchor;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::{ParsedCertificate, WebPkiClientVerifier};
use rustls::{RootCertStore, sign::CertifiedKey};
use syn::visit::{self, Visit};
use x509_parser::extensions::GeneralName;

use crate::ServicesConfig;

const THIRTY_DAYS_SECONDS: u64 = 30 * 24 * 60 * 60;
const INTERNAL_RPC_CREDENTIALS_IDENT: &str = "InternalRpcCredentials";

/// Run all offline internal RPC ownership checks against
/// `.github/services-config.json` and the Cargo workspace without requiring
/// `DOPPLER_TOKEN`.
pub(super) fn check_ownership(graph: &PackageGraph, services: &ServicesConfig) -> Result<()> {
    validate_inventory_declarations(graph, services)?;
    validate_internal_rpc_credentials_usage(graph, services)?;
    validate_transitive_rpc_crate_callers(graph, services)?;
    Ok(())
}

/// Validate RPC ownership offline and then validate live Doppler RPC
/// credentials for affected active `internal_rpc` owners declared in
/// `.github/services-config.json`, even for packages without a config binary.
pub(super) async fn validate_configs(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
) -> Result<()> {
    check_ownership(graph, services)?;

    // An empty diff means the job couldn't find the merge base. Validate
    // everything in that case, and when a shared input may change any service.
    let workspace = graph.workspace();
    let root = workspace.root().as_std_path();
    let check_all = should_check_all(root, changed);
    for (identity, project) in rpc_services(graph, changed, services, check_all)? {
        for environment in ["dev", "prd"] {
            validate_config(root, &project, environment, &identity)
                .await
                .with_context(|| {
                    format!("validating RPC credentials for {identity} in {project}/{environment}")
                })?;
        }
    }
    Ok(())
}

fn should_check_all(root: &Path, changed: &BTreeSet<PathBuf>) -> bool {
    changed.is_empty()
        || changed.iter().any(|file| {
            file.file_name()
                .is_some_and(|name| name == "Cargo.toml" || name == "Cargo.lock")
                || file == &root.join(crate::SERVICES_CONFIG)
                || file.starts_with(root.join("infra/stacks/internal-pki"))
                || file.starts_with(root.join("tooling/xtask"))
                || file == &root.join(".github/workflows/code_check_cloud_storage.yml")
        })
}

/// Map each workspace `[[bin]]` target name to the workspace package(s) that define it.
fn workspace_binary_packages(graph: &PackageGraph) -> BTreeMap<&str, Vec<&PackageId>> {
    let mut result: BTreeMap<&str, Vec<&PackageId>> = BTreeMap::new();
    for package in graph.workspace().iter() {
        for target in package.build_targets() {
            if let BuildTargetId::Binary(name) = target.id() {
                result.entry(name).or_default().push(package.id());
            }
        }
    }
    result
}

/// Map changed paths to the deepest workspace package whose manifest directory contains them.
fn changed_workspace_packages<'a>(
    graph: &'a PackageGraph,
    changed: &BTreeSet<PathBuf>,
) -> BTreeSet<&'a PackageId> {
    let package_dirs: Vec<(&PackageId, &Path)> = graph
        .workspace()
        .iter()
        .filter_map(|package| {
            let dir = package.manifest_path().parent()?.as_std_path();
            Some((package.id(), dir))
        })
        .collect();

    let mut result = BTreeSet::new();
    for path in changed {
        if let Some((pkg_id, _)) = package_dirs
            .iter()
            .filter(|(_, dir)| path.starts_with(dir))
            .max_by_key(|(_, dir)| dir.as_os_str().len())
        {
            result.insert(*pkg_id);
        }
    }
    result
}

/// Resolve the feature-aware normal target dependency closure of `package_ids`
/// (default features, no dev-dependencies, no build-only host dependencies).
///
/// Using `CargoSet` ensures optional feature-gated `*_rpc` dependencies on a
/// shared crate (for example a Lambda that pulls in an outbound crate without
/// enabling its RPC feature) are only included when actually enabled by the
/// binary's resolved feature set.
fn normal_target_dependency_closure<'a>(
    graph: &'a PackageGraph,
    package_ids: &[&'a PackageId],
) -> Result<PackageSet<'a>> {
    let initials = graph
        .resolve_ids(package_ids.iter().copied())
        .context("resolving workspace package ids")?
        .to_feature_set(StandardFeatures::Default);
    let features_only = graph.feature_graph().resolve_none();
    let mut cargo_options = CargoOptions::new();
    cargo_options.set_include_dev(false);
    let build = CargoSet::new(initials, features_only, &cargo_options)
        .context("resolving Cargo feature graph for normal dependencies")?;
    Ok(build.target_features().to_package_set())
}

/// Select the `(identity, doppler_project)` pairs to validate against Doppler
/// from `.github/services-config.json`'s `internal_rpc` declarations.
///
/// Inactive services (`bootstrap_pending.is_some()` or `deploy_enabled == Some(false)`)
/// are skipped, as are pre-declared owners whose binaries do not yet depend
/// transitively on any internal `*_rpc` crate or reference
/// `InternalRpcCredentials` in non-test code (so adding an identity to
/// `internal-pki` and `.github/services-config.json` before `pulumi up` does
/// not deadlock CI).
///
/// When `check_all` is false, an active RPC-using owner is selected only when
/// at least one changed path touches a package defining one of its binaries or
/// a crate in that package's transitive normal workspace dependency closure.
pub(super) fn rpc_services(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
    check_all: bool,
) -> Result<BTreeMap<String, String>> {
    let binary_packages = workspace_binary_packages(graph);
    let changed_packages = if check_all {
        BTreeSet::new()
    } else {
        changed_workspace_packages(graph, changed)
    };
    let mut result = BTreeMap::new();

    for config in services.services.values() {
        if !config.is_active() {
            continue;
        }
        for owner in &config.internal_rpc {
            let owner_package_ids: Vec<&PackageId> = owner
                .binaries
                .iter()
                .filter_map(|binary| binary_packages.get(binary.as_str()))
                .flatten()
                .copied()
                .collect();
            if owner_package_ids.is_empty() {
                continue;
            }

            let closure = normal_target_dependency_closure(graph, &owner_package_ids)?;

            let uses_rpc_crate = closure
                .packages(DependencyDirection::Forward)
                .filter(|package| package.in_workspace())
                .any(|package| {
                    !owner_package_ids.contains(&package.id())
                        && is_internal_rpc_service_crate(package.name())
                });

            let loads_credentials = if uses_rpc_crate {
                false
            } else {
                let mut found = false;
                for binary in &owner.binaries {
                    let Some(package_ids) = binary_packages.get(binary.as_str()) else {
                        continue;
                    };
                    for package_id in package_ids {
                        if !find_internal_rpc_credentials_hits(graph, package_id, binary)?
                            .is_empty()
                        {
                            found = true;
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
                found
            };

            if !uses_rpc_crate && !loads_credentials {
                continue;
            }

            if check_all
                || closure
                    .packages(DependencyDirection::Forward)
                    .filter(|package| package.in_workspace())
                    .any(|package| changed_packages.contains(package.id()))
            {
                result.insert(owner.identity.clone(), owner.doppler_project.clone());
            }
        }
    }

    Ok(result)
}

/// Verify structural invariants of `internal_rpc` declarations in
/// `.github/services-config.json`:
/// - every `identity` is unique across the entire inventory and non-empty;
/// - every `doppler_project` is non-empty;
/// - every `internal_rpc` entry lists at least one binary;
/// - every declared binary appears in its service's `deploy_binaries` or
///   `deploy_lambdas`, is owned by at most one identity across the entire
///   inventory, and (for active services) exists as a Cargo workspace `[[bin]]`
///   target.
pub(super) fn validate_inventory_declarations(
    graph: &PackageGraph,
    services: &ServicesConfig,
) -> Result<()> {
    let binary_packages = workspace_binary_packages(graph);
    let mut seen_identities: BTreeMap<&str, &str> = BTreeMap::new();
    let mut seen_binaries: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    let mut violations = Vec::new();

    for (service_name, service) in &services.services {
        let deployed: BTreeSet<&str> = service.deployed_binaries().collect();

        for owner in &service.internal_rpc {
            if owner.identity.trim().is_empty() {
                violations.push(format!(
                    "service '{service_name}' has an internal_rpc entry with an empty identity"
                ));
            } else if let Some(previous) =
                seen_identities.insert(owner.identity.as_str(), service_name.as_str())
            {
                violations.push(format!(
                    "duplicate internal_rpc identity '{}' declared in '{}' and '{}'",
                    owner.identity, previous, service_name
                ));
            }

            if owner.doppler_project.trim().is_empty() {
                violations.push(format!(
                    "service '{service_name}' internal_rpc identity '{}' has an empty doppler_project",
                    owner.identity
                ));
            }

            if owner.binaries.is_empty() {
                violations.push(format!(
                    "service '{service_name}' internal_rpc identity '{}' must declare at least one binary",
                    owner.identity
                ));
            }

            for binary in &owner.binaries {
                if !deployed.contains(binary.as_str()) {
                    violations.push(format!(
                        "internal_rpc binary '{binary}' for identity '{}' is not in '{service_name}' deploy_binaries or deploy_lambdas",
                        owner.identity
                    ));
                }
                if let Some((previous_service, previous_identity)) = seen_binaries.insert(
                    binary.as_str(),
                    (service_name.as_str(), owner.identity.as_str()),
                ) {
                    violations.push(format!(
                        "binary '{binary}' is assigned to multiple internal_rpc identities ('{previous_service}'/'{previous_identity}' and '{service_name}'/'{}')",
                        owner.identity
                    ));
                }
                if service.is_active() && !binary_packages.contains_key(binary.as_str()) {
                    violations.push(format!(
                        "active internal_rpc binary '{binary}' in service '{service_name}' does not match any workspace [[bin]] target"
                    ));
                }
            }
        }
    }

    ensure!(
        violations.is_empty(),
        "invalid internal_rpc inventory declarations:\n- {}",
        violations.join("\n- ")
    );
    Ok(())
}

/// Assert that every active deployed binary/lambda whose non-test source tree
/// references `InternalRpcCredentials` is declared under `internal_rpc[*].binaries`
/// for its service in `.github/services-config.json`.
pub(super) fn validate_internal_rpc_credentials_usage(
    graph: &PackageGraph,
    services: &ServicesConfig,
) -> Result<()> {
    let binary_packages = workspace_binary_packages(graph);
    let mut violations = Vec::new();

    for (service_name, service) in &services.services {
        if !service.is_active() {
            continue;
        }
        let declared: BTreeSet<&str> = service
            .internal_rpc
            .iter()
            .flat_map(|owner| owner.binaries.iter().map(String::as_str))
            .collect();

        for binary in service.deployed_binaries() {
            if declared.contains(binary) {
                continue;
            }
            let Some(package_ids) = binary_packages.get(binary) else {
                continue;
            };
            for package_id in package_ids {
                let hit_files = find_internal_rpc_credentials_hits(graph, package_id, binary)?;
                if !hit_files.is_empty() {
                    let files = hit_files
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    violations.push(format!(
                        "active binary '{binary}' in service '{service_name}' references {INTERNAL_RPC_CREDENTIALS_IDENT} ({files}) but is not declared under internal_rpc"
                    ));
                }
            }
        }
    }

    ensure!(
        violations.is_empty(),
        "undeclared {INTERNAL_RPC_CREDENTIALS_IDENT} usage:\n- {}",
        violations.join("\n- ")
    );
    Ok(())
}

/// Assert that every active deployed binary/lambda that transitively depends
/// (via feature-resolved normal workspace dependencies) on any `*_rpc` crate
/// (excluding `macro_rpc` and `firecracker_host_rpc`) is declared under
/// `internal_rpc[*].binaries` for its service in `.github/services-config.json`.
pub(super) fn validate_transitive_rpc_crate_callers(
    graph: &PackageGraph,
    services: &ServicesConfig,
) -> Result<()> {
    let binary_packages = workspace_binary_packages(graph);
    let mut violations = Vec::new();

    for (service_name, service) in &services.services {
        if !service.is_active() {
            continue;
        }
        let declared: BTreeSet<&str> = service
            .internal_rpc
            .iter()
            .flat_map(|owner| owner.binaries.iter().map(String::as_str))
            .collect();

        for binary in service.deployed_binaries() {
            if declared.contains(binary) {
                continue;
            }
            let Some(package_ids) = binary_packages.get(binary) else {
                continue;
            };

            let closure = normal_target_dependency_closure(graph, package_ids)?;

            let rpc_deps: BTreeSet<&str> = closure
                .packages(DependencyDirection::Forward)
                .filter(|package| {
                    package.in_workspace()
                        && !package_ids.contains(&package.id())
                        && is_internal_rpc_service_crate(package.name())
                })
                .map(|package| package.name())
                .collect();

            if !rpc_deps.is_empty() {
                let deps = rpc_deps.into_iter().collect::<Vec<_>>().join(", ");
                violations.push(format!(
                    "active binary '{binary}' in service '{service_name}' transitively depends on internal RPC crate(s) [{deps}] but is not declared under internal_rpc"
                ));
            }
        }
    }

    ensure!(
        violations.is_empty(),
        "undeclared transitive *_rpc callers:\n- {}",
        violations.join("\n- ")
    );
    Ok(())
}

async fn validate_config(
    root: &Path,
    project: &str,
    environment: &str,
    identity: &str,
) -> Result<()> {
    let config = doppler_config::DopplerConfig::builder()
        .token_from_env("DOPPLER_TOKEN")
        .project(project)
        .config(environment)
        .build()
        .context("configuring Doppler client")?;
    // Doppler errors can contain the response body. Keep it out of CI logs.
    let secrets = match config.load_raw().await {
        Ok(secrets) => secrets,
        Err(doppler_config::DopplerConfigError::ResponseStatus { status, .. })
            if status.as_u16() == 404 =>
        {
            // The deploy applies doppler-projects and internal-pki before any
            // service, so a project they declare is created, with this
            // certificate, by the first deploy that carries it.
            return declared_by_platform_stacks(root, project, identity).map(|()| {
                eprintln!(
                    "{project}/{environment} doesn't exist yet; the deploy's platform stacks create it with {identity}'s certificate"
                );
            });
        }
        Err(_) => bail!("could not read Doppler config"),
    };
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

/// Whether `doppler-projects` declares `project` and `internal-pki` issues
/// `identity` a certificate written to it: what the deploy's platform stacks
/// read before any service deploys.
pub(super) fn declared_by_platform_stacks(
    root: &Path,
    project: &str,
    identity: &str,
) -> Result<()> {
    let read = |path: &str| {
        std::fs::read_to_string(root.join(path)).with_context(|| format!("reading {path}"))
    };
    let projects = read("infra/stacks/doppler-projects/index.ts")?;
    if !projects.contains(&format!("'{project}'")) {
        bail!("Doppler project {project} doesn't exist and doppler-projects doesn't declare it");
    }
    let pki = read("infra/stacks/internal-pki/doppler-projects.ts")?;
    if !pki.contains(&format!("'{identity}': '{project}'")) {
        bail!(
            "Doppler project {project} doesn't exist and internal-pki issues {identity} no certificate in it"
        );
    }
    Ok(())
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

/// Workspace crates whose name ends in `_rpc` but that are transport or
/// non-Doppler-provisioned host crates rather than internal CA-mTLS services.
fn is_internal_rpc_service_crate(name: &str) -> bool {
    name.ends_with("_rpc") && !matches!(name, "macro_rpc" | "firecracker_host_rpc")
}

/// Find non-test `.rs` files in `package_id` (including `binary`'s build target
/// source if it sits outside `src/`) that reference `InternalRpcCredentials`.
fn find_internal_rpc_credentials_hits(
    graph: &PackageGraph,
    package_id: &PackageId,
    binary: &str,
) -> Result<Vec<PathBuf>> {
    let package = graph
        .metadata(package_id)
        .context("resolving workspace package metadata")?;
    let Some(pkg_dir) = package.manifest_path().parent() else {
        return Ok(Vec::new());
    };
    let src_dir = pkg_dir.join("src").into_std_path_buf();
    let mut hit_files = Vec::new();
    if src_dir.is_dir() {
        collect_non_test_ident_hits(&src_dir, INTERNAL_RPC_CREDENTIALS_IDENT, &mut hit_files)?;
    }

    for target in package.build_targets() {
        if matches!(target.id(), BuildTargetId::Binary(name) if name == binary) {
            let target_path = target.path().as_std_path();
            if !target_path.starts_with(&src_dir)
                && target_path.is_file()
                && !is_test_file_name(target_path)
            {
                let source = std::fs::read_to_string(target_path)
                    .with_context(|| format!("reading {}", target_path.display()))?;
                if non_test_source_references_ident(&source, INTERNAL_RPC_CREDENTIALS_IDENT)
                    .with_context(|| format!("parsing {}", target_path.display()))?
                {
                    hit_files.push(target_path.to_path_buf());
                }
            }
        }
    }

    Ok(hit_files)
}

fn is_test_file_name(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("test.rs" | "tests.rs")
    )
}

fn collect_non_test_ident_hits(dir: &Path, ident: &str, hits: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading directory {}", dir.display()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .with_context(|| format!("iterating directory {}", dir.display()))?
        .into_iter()
        .map(|entry| entry.path())
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            if matches!(
                path.file_name().and_then(|name| name.to_str()),
                Some("test" | "tests")
            ) {
                continue;
            }
            collect_non_test_ident_hits(&path, ident, hits)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") && !is_test_file_name(&path) {
            let source = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            if non_test_source_references_ident(&source, ident)
                .with_context(|| format!("parsing {}", path.display()))?
            {
                hits.push(path);
            }
        }
    }
    Ok(())
}

/// Parse Rust source with `syn` and detect references to `target_ident` outside
/// `#[cfg(test)]` / `#[cfg(all(..., test, ...))]`-gated syntax nodes.
fn non_test_source_references_ident(source: &str, target_ident: &str) -> Result<bool> {
    let file = syn::parse_file(source).context("parsing Rust source")?;
    let mut finder = NonTestIdentFinder {
        target_ident,
        found: false,
    };
    finder.visit_file(&file);
    Ok(finder.found)
}

struct NonTestIdentFinder<'a> {
    target_ident: &'a str,
    found: bool,
}

impl<'a> NonTestIdentFinder<'a> {
    fn scan_token_stream(&mut self, tokens: TokenStream) {
        if self.found {
            return;
        }
        for tree in tokens {
            match tree {
                TokenTree::Ident(ident) if ident == self.target_ident => {
                    self.found = true;
                    return;
                }
                TokenTree::Group(group) => {
                    self.scan_token_stream(group.stream());
                    if self.found {
                        return;
                    }
                }
                _ => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for NonTestIdentFinder<'_> {
    fn visit_file(&mut self, file: &'ast syn::File) {
        if self.found || has_cfg_test_attr(&file.attrs) {
            return;
        }
        visit::visit_file(self, file);
    }

    fn visit_attribute(&mut self, _attr: &'ast syn::Attribute) {
        // Ignore doc comments (`#[doc = "..."]`) and attribute metadata.
    }

    fn visit_item(&mut self, item: &'ast syn::Item) {
        if self.found || has_cfg_test_attr(item_attrs(item)) {
            return;
        }
        visit::visit_item(self, item);
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if self.found || has_cfg_test_attr(impl_item_attrs(item)) {
            return;
        }
        visit::visit_impl_item(self, item);
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if self.found || has_cfg_test_attr(trait_item_attrs(item)) {
            return;
        }
        visit::visit_trait_item(self, item);
    }

    fn visit_foreign_item(&mut self, item: &'ast syn::ForeignItem) {
        if self.found || has_cfg_test_attr(foreign_item_attrs(item)) {
            return;
        }
        visit::visit_foreign_item(self, item);
    }

    fn visit_field(&mut self, field: &'ast syn::Field) {
        if self.found || has_cfg_test_attr(&field.attrs) {
            return;
        }
        visit::visit_field(self, field);
    }

    fn visit_variant(&mut self, variant: &'ast syn::Variant) {
        if self.found || has_cfg_test_attr(&variant.attrs) {
            return;
        }
        visit::visit_variant(self, variant);
    }

    fn visit_fn_arg(&mut self, arg: &'ast syn::FnArg) {
        let attrs = match arg {
            syn::FnArg::Receiver(receiver) => receiver.attrs.as_slice(),
            syn::FnArg::Typed(pat_type) => pat_type.attrs.as_slice(),
        };
        if self.found || has_cfg_test_attr(attrs) {
            return;
        }
        visit::visit_fn_arg(self, arg);
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if self.found || has_cfg_test_attr(&arm.attrs) {
            return;
        }
        visit::visit_arm(self, arm);
    }

    fn visit_field_value(&mut self, field_value: &'ast syn::FieldValue) {
        if self.found || has_cfg_test_attr(&field_value.attrs) {
            return;
        }
        visit::visit_field_value(self, field_value);
    }

    fn visit_field_pat(&mut self, field_pat: &'ast syn::FieldPat) {
        if self.found || has_cfg_test_attr(&field_pat.attrs) {
            return;
        }
        visit::visit_field_pat(self, field_pat);
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        if self.found || has_cfg_test_attr(stmt_attrs(stmt)) {
            return;
        }
        visit::visit_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'ast syn::Expr) {
        if self.found || has_cfg_test_attr(expr_attrs(expr)) {
            return;
        }
        visit::visit_expr(self, expr);
    }

    fn visit_pat(&mut self, pat: &'ast syn::Pat) {
        if self.found || has_cfg_test_attr(pat_attrs(pat)) {
            return;
        }
        visit::visit_pat(self, pat);
    }

    fn visit_generic_param(&mut self, param: &'ast syn::GenericParam) {
        let attrs = match param {
            syn::GenericParam::Lifetime(lifetime) => lifetime.attrs.as_slice(),
            syn::GenericParam::Type(ty) => ty.attrs.as_slice(),
            syn::GenericParam::Const(constant) => constant.attrs.as_slice(),
        };
        if self.found || has_cfg_test_attr(attrs) {
            return;
        }
        visit::visit_generic_param(self, param);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if self.found {
            return;
        }
        visit::visit_macro(self, mac);
        self.scan_token_stream(mac.tokens.clone());
    }

    fn visit_ident(&mut self, ident: &'ast syn::Ident) {
        if ident == self.target_ident {
            self.found = true;
        }
    }
}

fn has_cfg_test_attr(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let Ok(meta) = attr.parse_args::<syn::Meta>() else {
            return false;
        };
        meta_requires_test(&meta)
    })
}

fn meta_requires_test(meta: &syn::Meta) -> bool {
    match meta {
        syn::Meta::Path(path) => path.is_ident("test"),
        syn::Meta::List(list) if list.path.is_ident("all") => {
            let Ok(nested) = list.parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            ) else {
                return false;
            };
            nested.iter().any(meta_requires_test)
        }
        // `not(test)` and `any(test, ...)` can compile in non-test builds.
        _ => false,
    }
}

fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Enum(item) => &item.attrs,
        syn::Item::ExternCrate(item) => &item.attrs,
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::ForeignMod(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Macro(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        syn::Item::Static(item) => &item.attrs,
        syn::Item::Struct(item) => &item.attrs,
        syn::Item::Trait(item) => &item.attrs,
        syn::Item::TraitAlias(item) => &item.attrs,
        syn::Item::Type(item) => &item.attrs,
        syn::Item::Union(item) => &item.attrs,
        syn::Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

fn impl_item_attrs(item: &syn::ImplItem) -> &[syn::Attribute] {
    match item {
        syn::ImplItem::Const(item) => &item.attrs,
        syn::ImplItem::Fn(item) => &item.attrs,
        syn::ImplItem::Type(item) => &item.attrs,
        syn::ImplItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

fn trait_item_attrs(item: &syn::TraitItem) -> &[syn::Attribute] {
    match item {
        syn::TraitItem::Const(item) => &item.attrs,
        syn::TraitItem::Fn(item) => &item.attrs,
        syn::TraitItem::Type(item) => &item.attrs,
        syn::TraitItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

fn foreign_item_attrs(item: &syn::ForeignItem) -> &[syn::Attribute] {
    match item {
        syn::ForeignItem::Fn(item) => &item.attrs,
        syn::ForeignItem::Static(item) => &item.attrs,
        syn::ForeignItem::Type(item) => &item.attrs,
        syn::ForeignItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

fn stmt_attrs(stmt: &syn::Stmt) -> &[syn::Attribute] {
    match stmt {
        syn::Stmt::Local(local) => &local.attrs,
        syn::Stmt::Item(item) => item_attrs(item),
        syn::Stmt::Expr(expr, _) => expr_attrs(expr),
        syn::Stmt::Macro(mac) => &mac.attrs,
    }
}

fn expr_attrs(expr: &syn::Expr) -> &[syn::Attribute] {
    match expr {
        syn::Expr::Array(expr) => &expr.attrs,
        syn::Expr::Assign(expr) => &expr.attrs,
        syn::Expr::Async(expr) => &expr.attrs,
        syn::Expr::Await(expr) => &expr.attrs,
        syn::Expr::Binary(expr) => &expr.attrs,
        syn::Expr::Block(expr) => &expr.attrs,
        syn::Expr::Break(expr) => &expr.attrs,
        syn::Expr::Call(expr) => &expr.attrs,
        syn::Expr::Cast(expr) => &expr.attrs,
        syn::Expr::Closure(expr) => &expr.attrs,
        syn::Expr::Const(expr) => &expr.attrs,
        syn::Expr::Continue(expr) => &expr.attrs,
        syn::Expr::Field(expr) => &expr.attrs,
        syn::Expr::ForLoop(expr) => &expr.attrs,
        syn::Expr::Group(expr) => &expr.attrs,
        syn::Expr::If(expr) => &expr.attrs,
        syn::Expr::Index(expr) => &expr.attrs,
        syn::Expr::Infer(expr) => &expr.attrs,
        syn::Expr::Let(expr) => &expr.attrs,
        syn::Expr::Lit(expr) => &expr.attrs,
        syn::Expr::Loop(expr) => &expr.attrs,
        syn::Expr::Macro(expr) => &expr.attrs,
        syn::Expr::Match(expr) => &expr.attrs,
        syn::Expr::MethodCall(expr) => &expr.attrs,
        syn::Expr::Paren(expr) => &expr.attrs,
        syn::Expr::Path(expr) => &expr.attrs,
        syn::Expr::Range(expr) => &expr.attrs,
        syn::Expr::RawAddr(expr) => &expr.attrs,
        syn::Expr::Reference(expr) => &expr.attrs,
        syn::Expr::Repeat(expr) => &expr.attrs,
        syn::Expr::Return(expr) => &expr.attrs,
        syn::Expr::Struct(expr) => &expr.attrs,
        syn::Expr::Try(expr) => &expr.attrs,
        syn::Expr::TryBlock(expr) => &expr.attrs,
        syn::Expr::Tuple(expr) => &expr.attrs,
        syn::Expr::Unary(expr) => &expr.attrs,
        syn::Expr::Unsafe(expr) => &expr.attrs,
        syn::Expr::While(expr) => &expr.attrs,
        syn::Expr::Yield(expr) => &expr.attrs,
        _ => &[],
    }
}

fn pat_attrs(pat: &syn::Pat) -> &[syn::Attribute] {
    match pat {
        syn::Pat::Const(pat) => &pat.attrs,
        syn::Pat::Ident(pat) => &pat.attrs,
        syn::Pat::Lit(pat) => &pat.attrs,
        syn::Pat::Macro(pat) => &pat.attrs,
        syn::Pat::Or(pat) => &pat.attrs,
        syn::Pat::Paren(pat) => &pat.attrs,
        syn::Pat::Path(pat) => &pat.attrs,
        syn::Pat::Range(pat) => &pat.attrs,
        syn::Pat::Reference(pat) => &pat.attrs,
        syn::Pat::Rest(pat) => &pat.attrs,
        syn::Pat::Slice(pat) => &pat.attrs,
        syn::Pat::Struct(pat) => &pat.attrs,
        syn::Pat::Tuple(pat) => &pat.attrs,
        syn::Pat::TupleStruct(pat) => &pat.attrs,
        syn::Pat::Type(pat) => &pat.attrs,
        syn::Pat::Wild(pat) => &pat.attrs,
        _ => &[],
    }
}
