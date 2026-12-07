//! `cargo x deps [--check]` regenerates (or, with `--check`, verifies) the
//! generated dependency artifacts:
//!
//! - root `[workspace.dependencies]` entries for every workspace crate, with
//!   members depending on each other through them (see `workspace_deps`).
//! - `workspace_hack/Cargo.toml` (via the hakari engine): pins every
//!   third-party dep to its union feature set so a solo `cargo build -p X`
//!   resolves the same features as the union-built crane dep layers, keeping
//!   the warm dependency caches exact fingerprint matches.
//! - `.github/workspace-dep-closures.json`: every workspace crate's
//!   transitive workspace dependency closure, consumed by flake.nix to build
//!   pruned per-artifact deploy sources.
//!
//! It then runs the crate layer check (`.config/layers.toml`), which fails the
//! run on a new violation, a stale allow or an unassigned crate.
//!
//! They run from the hakari/guppy/toml_edit versions pinned in Cargo.lock, so
//! local runs and CI cannot disagree about generator versions. `just rust hakari`
//! wraps the regenerate mode; CI runs `--check` and fails on drift.

mod closures;
mod hakari_ops;
mod layers;
mod workspace_deps;

use anyhow::{Result, bail};
use guppy::graph::PackageGraph;
use xtask_graph::build_graph;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run_deps(false),
        ["--check"] => run_deps(true),
        _ => bail!("usage: cargo x deps [--check]"),
    }
}

fn run_deps(check: bool) -> Result<()> {
    let graph = build_graph(check)?;

    let mut drift: Vec<String> = Vec::new();
    // Rewritten manifests change the graph hakari reads, so rebuild it.
    let graph = if workspace_deps::run(&graph, check, &mut drift)? {
        build_graph(false)?
    } else {
        graph
    };
    let hakari_changed = hakari_ops::run(&graph, check, &mut drift)?;

    // The hakari step may have edited manifests (hack contents or member dep
    // lines); recompute the graph so the closure map sees the result. The
    // fresh `cargo metadata` also refreshes Cargo.lock after those edits.
    let graph: PackageGraph = if hakari_changed {
        build_graph(false)?
    } else {
        graph
    };
    closures::run(&graph, check, &mut drift)?;
    // Report-only until the baseline in .config/layers.toml is burned down.
    layers::run(&graph)?;

    if !drift.is_empty() {
        bail!(
            "generated dependency artifacts are stale:\n  - {}\nrun `just rust hakari` (or `cargo x deps`) from the repository root and commit the result",
            drift.join("\n  - ")
        );
    }
    Ok(())
}
