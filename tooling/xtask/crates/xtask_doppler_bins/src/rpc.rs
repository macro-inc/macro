use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use guppy::PackageId;
use guppy::graph::{BuildTargetId, DependencyDirection, PackageGraph};
use rustls::client::verify_server_cert_signed_by_trust_anchor;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::{ParsedCertificate, WebPkiClientVerifier};
use rustls::{RootCertStore, sign::CertifiedKey};
use x509_parser::extensions::GeneralName;

use crate::ServicesConfig;

const THIRTY_DAYS_SECONDS: u64 = 30 * 24 * 60 * 60;

/// Validate RPC credentials for active `internal_rpc` owners declared in
/// `.github/services-config.json`, even for packages without a config binary.
pub(super) async fn validate_configs(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
) -> Result<()> {
    validate_inventory_declarations(graph, services)?;

    // An empty diff means the job couldn't find the merge base. Validate
    // everything in that case, and when a shared input may change any service.
    let workspace = graph.workspace();
    let root = workspace.root().as_std_path();
    let check_all = should_check_all(root, changed);
    for (identity, project) in rpc_services(graph, changed, services, check_all)? {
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

            let closure = graph
                .query_forward(owner_package_ids.iter().copied())
                .context("querying workspace dependency closure for internal_rpc binaries")?
                .resolve_with_fn(|_, link| link.normal().is_present() && link.to().in_workspace());

            let uses_rpc_crate = closure
                .packages(DependencyDirection::Forward)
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
///   `deploy_lambdas`, is owned by at most one identity, and (for active
///   services) exists as a Cargo workspace `[[bin]]` target.
pub(super) fn validate_inventory_declarations(
    graph: &PackageGraph,
    services: &ServicesConfig,
) -> Result<()> {
    let binary_packages = workspace_binary_packages(graph);
    let mut seen_identities: BTreeMap<&str, &str> = BTreeMap::new();
    let mut violations = Vec::new();

    for (service_name, service) in &services.services {
        let deployed: BTreeSet<&str> = service.deployed_binaries().collect();
        let mut seen_binaries: BTreeMap<&str, &str> = BTreeMap::new();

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
                if let Some(previous_identity) =
                    seen_binaries.insert(binary.as_str(), owner.identity.as_str())
                {
                    violations.push(format!(
                        "binary '{binary}' in service '{service_name}' is assigned to multiple internal_rpc identities ('{previous_identity}' and '{}')",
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

const INTERNAL_RPC_CREDENTIALS_IDENT: &str = "InternalRpcCredentials";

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
                if non_test_source_references_ident(&source, INTERNAL_RPC_CREDENTIALS_IDENT) {
                    hit_files.push(target_path.to_path_buf());
                }
            }
        }
    }

    Ok(hit_files)
}

/// Assert that every active deployed binary/lambda whose non-test source tree
/// references `InternalRpcCredentials` is declared under `internal_rpc[*].binaries`
/// for its service in `.github/services-config.json`.
#[cfg(test)]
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
/// (via normal workspace dependencies) on any `*_rpc` crate (excluding
/// `macro_rpc` and `firecracker_host_rpc`) is declared under
/// `internal_rpc[*].binaries` for its service in `.github/services-config.json`.
#[cfg(test)]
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

            let closure = graph
                .query_forward(package_ids.iter().copied())
                .context("querying transitive normal workspace dependencies")?
                .resolve_with_fn(|_, link| link.normal().is_present() && link.to().in_workspace());

            let rpc_deps: BTreeSet<&str> = closure
                .packages(DependencyDirection::Forward)
                .filter(|package| {
                    !package_ids.contains(&package.id())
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
            if non_test_source_references_ident(&source, ident) {
                hits.push(path);
            }
        }
    }
    Ok(())
}

/// Scan Rust source for whole-word references to `target_ident`, skipping
/// comments, string/char literals, and items annotated with `#[cfg(test)]`.
fn non_test_source_references_ident(source: &str, target_ident: &str) -> bool {
    let bytes = source.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        if let Some(next) = skip_trivia_or_literal(bytes, index) {
            index = next;
            continue;
        }

        // Outer attribute: check for `#[cfg(test)]` (or `#[cfg(all(..., test, ...))]`)
        // and skip the entire annotated item when present.
        if bytes[index] == b'#'
            && bytes.get(index + 1) == Some(&b'[')
            && let Some((attr_body, after_attr)) = read_balanced_brackets(bytes, index + 1)
        {
            if is_cfg_test_attribute(attr_body) {
                index = skip_cfg_test_item(bytes, after_attr);
                continue;
            }
            index = after_attr;
            continue;
        }

        if let Some((ident, next)) = read_identifier(bytes, index) {
            if ident == target_ident {
                return true;
            }
            index = next;
            continue;
        }

        index += 1;
    }

    false
}

fn skip_trivia_or_literal(bytes: &[u8], index: usize) -> Option<usize> {
    let byte = bytes[index];

    if byte.is_ascii_whitespace() {
        let mut cursor = index + 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        return Some(cursor);
    }

    // Line comment.
    if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
        let mut cursor = index + 2;
        while cursor < bytes.len() && bytes[cursor] != b'\n' {
            cursor += 1;
        }
        return Some(cursor);
    }

    // Nested block comment.
    if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
        let mut cursor = index + 2;
        let mut depth = 1usize;
        while cursor < bytes.len() && depth > 0 {
            if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
                depth += 1;
                cursor += 2;
            } else if bytes[cursor] == b'*' && bytes.get(cursor + 1) == Some(&b'/') {
                depth -= 1;
                cursor += 2;
            } else {
                cursor += 1;
            }
        }
        return Some(cursor);
    }

    // Raw string literals: `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`, `cr"..."`, `cr#"..."#`.
    if let Some(after_raw) = try_skip_raw_string(bytes, index) {
        return Some(after_raw);
    }

    // Byte or C string literals: `b"..."`, `c"..."`.
    if matches!(byte, b'b' | b'c') && bytes.get(index + 1) == Some(&b'"') {
        return Some(skip_quoted(bytes, index + 2, b'"'));
    }

    // Byte literal: `b'...'`.
    if byte == b'b' && bytes.get(index + 1) == Some(&b'\'') {
        return Some(skip_quoted(bytes, index + 2, b'\''));
    }

    // Regular string literal.
    if byte == b'"' {
        return Some(skip_quoted(bytes, index + 1, b'"'));
    }

    // Char literal (as opposed to a lifetime like `'a` or `'static`).
    if byte == b'\'' {
        if bytes.get(index + 1) == Some(&b'\\') {
            return Some(skip_quoted(bytes, index + 1, b'\''));
        }
        if let Ok(rest) = std::str::from_utf8(&bytes[index + 1..]) {
            let mut chars = rest.chars();
            if let Some(ch) = chars.next()
                && ch != '\''
                && chars.next() == Some('\'')
            {
                return Some(index + 1 + ch.len_utf8() + 1);
            }
        }
        return Some(index + 1);
    }

    None
}

fn try_skip_raw_string(bytes: &[u8], index: usize) -> Option<usize> {
    let prefix_end = if bytes[index] == b'r' {
        index + 1
    } else if matches!(bytes[index], b'b' | b'c') && bytes.get(index + 1) == Some(&b'r') {
        index + 2
    } else {
        return None;
    };

    let mut hashes = 0usize;
    let mut cursor = prefix_end;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'"') {
        return None;
    }
    cursor += 1;

    while cursor < bytes.len() {
        if bytes[cursor] == b'"' {
            let end_hashes = cursor + 1 + hashes;
            if end_hashes <= bytes.len() && bytes[cursor + 1..end_hashes].iter().all(|b| *b == b'#')
            {
                return Some(end_hashes);
            }
        }
        cursor += 1;
    }
    Some(bytes.len())
}

fn skip_quoted(bytes: &[u8], mut cursor: usize, quote: u8) -> usize {
    while cursor < bytes.len() {
        if bytes[cursor] == b'\\' {
            cursor = (cursor + 2).min(bytes.len());
            continue;
        }
        if bytes[cursor] == quote {
            return cursor + 1;
        }
        cursor += 1;
    }
    bytes.len()
}

fn read_balanced_brackets(bytes: &[u8], open_index: usize) -> Option<(&str, usize)> {
    if bytes.get(open_index) != Some(&b'[') {
        return None;
    }
    let mut cursor = open_index + 1;
    let mut depth = 1usize;
    while cursor < bytes.len() && depth > 0 {
        if let Some(next) = skip_trivia_or_literal(bytes, cursor) {
            cursor = next;
            continue;
        }
        match bytes[cursor] {
            b'[' => depth += 1,
            b']' => depth -= 1,
            _ => {}
        }
        cursor += 1;
    }
    if depth != 0 {
        return None;
    }
    let body = std::str::from_utf8(&bytes[open_index + 1..cursor - 1]).ok()?;
    Some((body, cursor))
}

fn is_cfg_test_attribute(attr_body: &str) -> bool {
    let compact: String = attr_body
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .collect();
    if compact == "cfg(test)" {
        return true;
    }
    let Some(inner) = compact
        .strip_prefix("cfg(all(")
        .and_then(|rest| rest.strip_suffix("))"))
    else {
        return false;
    };
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if &inner[start..idx] == "test" {
                    return true;
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    &inner[start..] == "test"
}

fn skip_cfg_test_item(bytes: &[u8], mut cursor: usize) -> usize {
    // Skip any whitespace, comments, or stacked outer attributes before the item.
    while cursor < bytes.len() {
        if let Some(next) = skip_trivia_or_literal(bytes, cursor) {
            cursor = next;
            continue;
        }
        if bytes[cursor] == b'#'
            && bytes.get(cursor + 1) == Some(&b'[')
            && let Some((_, after_attr)) = read_balanced_brackets(bytes, cursor + 1)
        {
            cursor = after_attr;
            continue;
        }
        break;
    }

    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut seen_brace = false;

    while cursor < bytes.len() {
        if let Some(next) = skip_trivia_or_literal(bytes, cursor) {
            cursor = next;
            continue;
        }
        match bytes[cursor] {
            b'{' => {
                brace_depth += 1;
                seen_brace = true;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                if brace_depth == 0 && seen_brace {
                    return cursor + 1;
                }
            }
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b';' if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                return cursor + 1;
            }
            _ => {}
        }
        cursor += 1;
    }
    bytes.len()
}

fn read_identifier(bytes: &[u8], index: usize) -> Option<(&str, usize)> {
    let start = if bytes[index] == b'r'
        && bytes.get(index + 1) == Some(&b'#')
        && bytes
            .get(index + 2)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        index + 2
    } else if bytes[index].is_ascii_alphabetic() || bytes[index] == b'_' {
        index
    } else {
        return None;
    };

    let mut end = start + 1;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let ident = std::str::from_utf8(&bytes[start..end]).ok()?;
    Some((ident, end))
}
