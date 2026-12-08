//! `cargo x doppler-bins <changed-files-path>`
//!
//! Computes which "doppler config" validation binaries are affected by a set of
//! changed files, for Rust service CI.
//!
//! A handful of services ship a `doppler_config` binary — a `[[bin]]` whose
//! source is `src/doppler_config.rs` — that loads the service's `Config` from
//! Doppler for both the dev and prod environments. It is a config-contract
//! check: if the code expects a field Doppler doesn't have, the binary fails.
//! CI only needs to run it for a service when that service's config could have
//! changed, i.e. when any feature `config.rs`, `src/doppler_config.rs`, or
//! `Cargo.toml` changed.
//! Services explicitly awaiting bootstrap in `.github/services-config.json`
//! defer this live check. Changing the inventory revalidates every ready service,
//! so removing that marker cannot bypass its first config validation.
//!
//! Input is a newline-delimited file of paths relative to the repository root
//! (typically `git diff --name-only ...`). Output is the affected bin names, one
//! per line, sorted and deduplicated.
//!
//! With `--check-rpc-ownership`, runs the offline internal RPC ownership checks
//! against `.github/services-config.json` and the Cargo workspace (no
//! `DOPPLER_TOKEN` required).
//!
//! With `--validate-rpc`, runs those ownership checks and validates the
//! affected deployments' internal RPC credentials against their Doppler
//! configs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use guppy::graph::{BuildTargetId, PackageGraph};
use xtask_graph::build_graph;

mod rpc;

#[cfg(test)]
mod test;

/// Source path (relative to a crate root) of a service's doppler-config binary.
const DOPPLER_CONFIG_SRC: &str = "src/doppler_config.rs";
const SERVICES_CONFIG: &str = ".github/services-config.json";

#[derive(serde::Deserialize)]
struct ServicesConfig {
    services: BTreeMap<String, ServiceConfig>,
}

#[derive(serde::Deserialize)]
struct ServiceConfig {
    bootstrap_pending: Option<String>,
    #[serde(default)]
    deploy_enabled: Option<bool>,
    #[serde(default)]
    deploy_binaries: Vec<String>,
    #[serde(default)]
    deploy_lambdas: Vec<String>,
    #[serde(default)]
    internal_rpc: Vec<InternalRpcOwner>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
struct InternalRpcOwner {
    identity: String,
    doppler_project: String,
    binaries: Vec<String>,
}

impl ServiceConfig {
    fn is_active(&self) -> bool {
        self.bootstrap_pending.is_none() && self.deploy_enabled != Some(false)
    }

    fn deployed_binaries(&self) -> impl Iterator<Item = &str> {
        self.deploy_binaries
            .iter()
            .chain(&self.deploy_lambdas)
            .map(String::as_str)
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--check-rpc-ownership"] => {
            let graph = build_graph(true)?;
            let services = read_services(&graph)?;
            rpc::check_ownership(&graph, &services)
        }
        [changed_files_path] => {
            // Read-only: `--locked` so computing the filter never rewrites Cargo.lock.
            let graph = build_graph(true)?;
            run(&graph, Path::new(changed_files_path))
        }
        ["--validate-rpc", changed_files_path] => {
            let graph = build_graph(true)?;
            let changed = read_changed_files(&graph, Path::new(changed_files_path))?;
            let services = read_services(&graph)?;
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(rpc::validate_configs(&graph, &changed, &services))
        }
        _ => bail!(
            "usage: cargo x doppler-bins [--check-rpc-ownership | --validate-rpc <changed-files-path> | <changed-files-path>]"
        ),
    }
}

fn run(graph: &PackageGraph, changed_files_path: &Path) -> Result<()> {
    let changed = read_changed_files(graph, changed_files_path)?;
    let services = read_services(graph)?;
    for bin in config_bins(graph, &changed, &services)? {
        println!("{bin}");
    }
    Ok(())
}

fn read_services(graph: &PackageGraph) -> Result<ServicesConfig> {
    let path = graph.workspace().root().join(SERVICES_CONFIG);
    serde_json::from_slice(&std::fs::read(path).context("reading service inventory")?)
        .context("parsing service inventory")
}

fn read_changed_files(
    graph: &PackageGraph,
    changed_files_path: &Path,
) -> Result<BTreeSet<PathBuf>> {
    let repo_root = graph.workspace().root();
    let changed_files = std::fs::read_to_string(changed_files_path).with_context(|| {
        format!(
            "reading changed files from {}",
            changed_files_path.display()
        )
    })?;
    Ok(changed_files
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| repo_root.join(line).into_std_path_buf())
        .collect())
}

fn config_bins(
    graph: &PackageGraph,
    changed: &BTreeSet<PathBuf>,
    services: &ServicesConfig,
) -> Result<BTreeSet<String>> {
    let workspace = graph.workspace();
    let inventory_changed =
        changed.contains(&workspace.root().join(SERVICES_CONFIG).into_std_path_buf());
    let mut bins = BTreeSet::new();
    for package in workspace.iter() {
        // Only services that actually ship a `src/doppler_config.rs` binary.
        let Some(bin_name) = package
            .build_targets()
            .find_map(|target| match target.id() {
                BuildTargetId::Binary(name) if target.path().ends_with(DOPPLER_CONFIG_SRC) => {
                    Some(name)
                }
                _ => None,
            })
        else {
            continue;
        };

        if let Some((service, reason)) = services.services.iter().find_map(|(name, service)| {
            let reason = service.bootstrap_pending.as_ref()?;
            package
                .build_targets()
                .any(|target| match target.id() {
                    BuildTargetId::Binary(name) => service
                        .deploy_binaries
                        .iter()
                        .chain(&service.deploy_lambdas)
                        .any(|binary| binary == name),
                    _ => false,
                })
                .then_some((name, reason))
        }) {
            eprintln!("Deferring {service} live Doppler validation: {reason}");
            continue;
        }

        let dir = package
            .manifest_path()
            .parent()
            .with_context(|| format!("manifest {} has no parent", package.manifest_path()))?;

        // Re-validate when the config schema, the validator, or the manifest changes.
        let triggers = [
            dir.join("src/config.rs").into_std_path_buf(),
            dir.join(DOPPLER_CONFIG_SRC).into_std_path_buf(),
            dir.join("Cargo.toml").into_std_path_buf(),
        ];
        let feature_config_changed = changed.iter().any(|path| {
            path.starts_with(dir.join("src").as_std_path())
                && path.file_name().is_some_and(|name| name == "config.rs")
        });
        if inventory_changed
            || feature_config_changed
            || triggers.iter().any(|trigger| changed.contains(trigger))
        {
            bins.insert(bin_name.to_owned());
        }
    }

    Ok(bins)
}
