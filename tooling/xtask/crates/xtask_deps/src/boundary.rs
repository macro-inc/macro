//! The Cargo dependency boundary around Macro Connect.
//!
//! Connect's packages are the workspace packages named `connect_*`. Macro
//! packages may depend on `connect_client` alone, as any Connect customer
//! would, so `connect_client` itself depends on no other Connect package.
//! Connect packages may depend on each other, on `workspace-hack`, and on
//! Macro's platform crates ([`PLATFORM`]), never on Macro's product crates.
//! Only direct dependencies are checked.

use anyhow::{Result, bail};
use guppy::graph::PackageGraph;

/// Macro crates a Connect package may depend on: configuration, telemetry,
/// HTTP layers, AWS setup, and upstream error answers. Nothing that knows
/// about Macro's users, documents or database.
const PLATFORM: [&str; 8] = [
    "macro_aws_config",
    "macro_config",
    "macro_entrypoint",
    "macro_env",
    "macro_env_var",
    "macro_tower_layers",
    "upstream_error",
    "workspace-hack",
];

/// Connect's public client, the one Connect package Macro may use.
const CLIENT: &str = "connect_client";

fn is_connect(name: &str) -> bool {
    name.starts_with("connect_")
}

/// Every boundary violation of one workspace package's direct workspace
/// dependencies.
fn violations<'a>(name: &str, dependencies: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found = Vec::new();
    for dependency in dependencies {
        if name == CLIENT && is_connect(dependency) {
            // What Macro may use must not pull Connect's internals in with it.
            found.push(format!(
                "{name} -> {dependency}: {CLIENT} may use no other Connect package, since Macro packages depend on it"
            ));
        } else if is_connect(name) {
            if !is_connect(dependency) && !PLATFORM.contains(&dependency) {
                found.push(format!(
                    "{name} -> {dependency}: a Connect package may use only Connect packages and Macro's platform crates ({})",
                    PLATFORM.join(", ")
                ));
            }
        } else if is_connect(dependency) && dependency != CLIENT {
            found.push(format!(
                "{name} -> {dependency}: a Macro package may use only {CLIENT} from Connect"
            ));
        }
    }
    found
}

pub fn check(graph: &PackageGraph) -> Result<()> {
    let mut all = Vec::new();
    for package in graph.workspace().iter() {
        let dependencies: Vec<&str> = package
            .direct_links()
            .filter(|link| link.to().in_workspace())
            .map(|link| link.to().name())
            .collect();
        all.extend(violations(package.name(), dependencies));
    }
    if !all.is_empty() {
        bail!("Macro Connect dependency boundary:\n{}", all.join("\n"));
    }
    Ok(())
}

#[cfg(test)]
mod test;
