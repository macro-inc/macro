//! Crate layer check: reads `.config/layers.toml` and reports workspace
//! dependency edges that cross layers in a direction the config does not
//! allow. Blocking: a new violation, a stale `[[allow]]`, an unassigned crate
//! or a layer path matching no crate fails the run. The `[[allow]]` baseline
//! lists today's violations with their reasons; burn it down, never grow it.
//!
//! A crate's layer comes from its directory (path globs), so moving a crate
//! into its group directory is what places it. Edges are matched by package
//! name in `[[allow]]`, so allow entries survive directory moves.
//!
//! A layer with a `[layer.forbid]` table (the `core` layer of split crate
//! families) also may not reach I/O: no listed external package or feature
//! may be a normal dependency of its crates, or of the workspace crates they
//! reach through the layers named in `through`, with the features they turn
//! on. Crates of other layers (an unsplit domain crate) are not followed;
//! they are checked once they split. With `facades = true`, depending on a
//! split family's facade (the crate whose directory holds a crate of this
//! layer in `core/`) is forbidden too: depend on that family's core.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail};
use glob::{MatchOptions, Pattern};
use guppy::graph::feature::StandardFeatures;
use guppy::graph::{DependencyDirection, PackageGraph};
use serde::Deserialize;

const CONFIG_REL: &str = ".config/layers.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerConfig {
    /// Crate directories left out of the check entirely (workspace-hack).
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(rename = "layer")]
    pub layers: Vec<Layer>,
    #[serde(default, rename = "allow")]
    pub allows: Vec<Allow>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub name: String,
    /// Workspace-relative crate directory globs (`crates/types/**`,
    /// `crates/types/ids/bot_id`).
    pub paths: Vec<String>,
    /// Layers whose crates this layer may depend on, its own included.
    pub may_depend_on: Vec<String>,
    /// Packages outside those layers this layer may still depend on.
    #[serde(default)]
    pub may_depend_on_packages: Vec<String>,
    /// Only dev-dependencies may point at this layer's crates.
    #[serde(default)]
    pub dev_only: bool,
    /// Layers this one wins over when a crate's directory matches both
    /// (`crates/*/*/core` inside the `crates/comms/**` domain glob).
    #[serde(default)]
    pub overrides: Vec<String>,
    /// I/O this layer's crates may not reach.
    #[serde(default)]
    pub forbid: Option<Forbid>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forbid {
    /// External package name globs (`sqlx`, `aws-sdk-*`).
    #[serde(default)]
    pub packages: Vec<String>,
    /// External package -> features it may not have (`tokio = ["net"]`).
    #[serde(default)]
    pub features: BTreeMap<String, Vec<String>>,
    /// Layers whose crates are followed when looking for forbidden
    /// dependencies; the layer itself is always followed.
    #[serde(default)]
    pub through: Vec<String>,
    /// Forbid depending on a split family's facade.
    #[serde(default)]
    pub facades: bool,
}

/// A normal or build dependency that is on for a crate of a layer with a
/// `forbid` table, resolved from that crate with all its features.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveLink {
    pub from: String,
    pub to: String,
    pub to_in_workspace: bool,
}

/// What a forbid-table crate reaches: its active links and the features
/// each external package ends up with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reach {
    pub links: Vec<ActiveLink>,
    pub features: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forbidden {
    /// The crate of the forbidding layer.
    pub krate: String,
    /// The crate whose dependency it is (`krate` itself, or one it reaches).
    pub via: String,
    pub to: String,
    pub what: ForbiddenKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForbiddenKind {
    Package,
    Features(Vec<String>),
    Facade { core: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    pub from: String,
    pub to: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crate {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    /// A normal or build dependency (possibly also a dev-dependency).
    Normal,
    DevOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub from: String,
    pub from_layer: String,
    pub to: String,
    pub to_layer: String,
    pub kind: EdgeKind,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Violating edges with no `[[allow]]` entry.
    pub violations: Vec<Violation>,
    /// Violating edges covered by an `[[allow]]` entry.
    pub allowed: Vec<Violation>,
    /// `[[allow]]` entries that match no violating edge.
    pub stale_allows: Vec<Allow>,
    /// Crates no layer path matches.
    pub unassigned: Vec<String>,
    /// Layer or ignore paths without glob characters that match no crate:
    /// the crate moved or was removed.
    pub unmatched_paths: Vec<String>,
    /// I/O a `forbid` layer's crate reaches. No allows.
    pub forbidden: Vec<Forbidden>,
}

impl Report {
    /// Nothing to fix: no new violation, stale allow, unassigned crate or
    /// unmatched layer path. Allowed (baselined) violations do not count.
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
            && self.stale_allows.is_empty()
            && self.unassigned.is_empty()
            && self.unmatched_paths.is_empty()
            && self.forbidden.is_empty()
    }
}

const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

struct CompiledPath<'c> {
    source: &'c str,
    pattern: Pattern,
}

fn compile(paths: &[String]) -> Result<Vec<CompiledPath<'_>>> {
    paths
        .iter()
        .map(|source| {
            let pattern = Pattern::new(source)
                .map_err(|error| anyhow::anyhow!("invalid layer path glob `{source}`: {error}"))?;
            Ok(CompiledPath { source, pattern })
        })
        .collect()
}

fn matches(paths: &[CompiledPath<'_>], crate_path: &str) -> bool {
    paths
        .iter()
        .any(|path| path.pattern.matches_with(crate_path, MATCH_OPTIONS))
}

type LayerAssignments<'c> = (BTreeMap<String, &'c Layer>, BTreeSet<String>, Vec<String>);

/// Each crate's layer, after `ignore`. Errors when a crate matches two
/// layers and neither overrides the other.
pub fn assign<'c>(config: &'c LayerConfig, crates: &[Crate]) -> Result<LayerAssignments<'c>> {
    let ignore_paths = compile(&config.ignore)?;
    let layer_paths = config
        .layers
        .iter()
        .map(|layer| compile(&layer.paths))
        .collect::<Result<Vec<_>>>()?;
    let mut ignored = BTreeSet::new();
    let mut layer_of = BTreeMap::new();
    let mut unassigned = Vec::new();
    for krate in crates {
        if matches(&ignore_paths, &krate.path) {
            ignored.insert(krate.name.clone());
            continue;
        }
        let mut found: Option<&Layer> = None;
        for (layer, paths) in config.layers.iter().zip(&layer_paths) {
            if !matches(paths, &krate.path) {
                continue;
            }
            found = match found {
                None => Some(layer),
                Some(first) if first.overrides.contains(&layer.name) => Some(first),
                Some(first) if layer.overrides.contains(&first.name) => Some(layer),
                Some(first) => bail!(
                    "crate `{}` ({}) is in two layers: `{}` and `{}`",
                    krate.name,
                    krate.path,
                    first.name,
                    layer.name
                ),
            };
        }
        match found {
            Some(layer) => {
                layer_of.insert(krate.name.clone(), layer);
            }
            None => unassigned.push(krate.name.clone()),
        }
    }
    unassigned.sort();
    Ok((layer_of, ignored, unassigned))
}

/// The crates the forbid check resolves: those of layers with a `forbid`
/// table, with the layers each may be followed through.
pub fn forbid_roots<'c>(
    config: &'c LayerConfig,
    crates: &[Crate],
) -> Result<Vec<(String, &'c Forbid, BTreeSet<String>)>> {
    let (layer_of, _, _) = assign(config, crates)?;
    let mut roots = Vec::new();
    for krate in crates {
        let Some(layer) = layer_of.get(&krate.name) else {
            continue;
        };
        if let Some(forbid) = &layer.forbid {
            let mut through: BTreeSet<String> = forbid.through.iter().cloned().collect();
            through.insert(layer.name.clone());
            let names = layer_of
                .iter()
                .filter(|(_, l)| through.contains(&l.name))
                .map(|(n, _)| n.clone())
                .collect();
            roots.push((krate.name.clone(), forbid, names));
        }
    }
    Ok(roots)
}

/// Forbidden I/O each forbid-layer crate reaches. `reaches` holds, per such
/// crate, its resolved links (see [`run`]); `through` the crates followed.
pub fn check_forbidden(
    config: &LayerConfig,
    crates: &[Crate],
    reaches: &BTreeMap<String, Reach>,
) -> Result<Vec<Forbidden>> {
    let roots = forbid_roots(config, crates)?;
    let (layer_of, _, _) = assign(config, crates)?;
    let path_of: BTreeMap<&str, &str> = crates
        .iter()
        .map(|krate| (krate.name.as_str(), krate.path.as_str()))
        .collect();
    let mut out = Vec::new();
    for (root, forbid, through) in roots {
        let packages = forbid
            .packages
            .iter()
            .map(|source| {
                Pattern::new(source).map_err(|error| {
                    anyhow::anyhow!("invalid forbid package glob `{source}`: {error}")
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let root_layer = layer_of.get(&root).map(|l| l.name.as_str());
        let Some(reach) = reaches.get(&root) else {
            continue;
        };
        let mut followed = BTreeSet::from([root.clone()]);
        let mut todo = vec![root.clone()];
        while let Some(from) = todo.pop() {
            for link in reach.links.iter().filter(|link| link.from == from) {
                if link.to_in_workspace {
                    if forbid.facades
                        && let Some(dir) = path_of.get(link.to.as_str())
                    {
                        let core_dir = format!("{dir}/core");
                        if let Some(core) = crates.iter().find(|krate| {
                            krate.path == core_dir
                                && layer_of.get(&krate.name).map(|l| l.name.as_str()) == root_layer
                        }) {
                            out.push(Forbidden {
                                krate: root.clone(),
                                via: from.clone(),
                                to: link.to.clone(),
                                what: ForbiddenKind::Facade {
                                    core: core.name.clone(),
                                },
                            });
                            continue;
                        }
                    }
                    if through.contains(&link.to) && followed.insert(link.to.clone()) {
                        todo.push(link.to.clone());
                    }
                    continue;
                }
                if packages.iter().any(|p| p.matches(&link.to)) {
                    out.push(Forbidden {
                        krate: root.clone(),
                        via: from.clone(),
                        to: link.to.clone(),
                        what: ForbiddenKind::Package,
                    });
                }
                if let Some(banned) = forbid.features.get(&link.to) {
                    let on: Vec<String> = reach
                        .features
                        .get(&link.to)
                        .into_iter()
                        .flatten()
                        .filter(|f| banned.contains(f))
                        .cloned()
                        .collect();
                    if !on.is_empty() {
                        out.push(Forbidden {
                            krate: root.clone(),
                            via: from.clone(),
                            to: link.to.clone(),
                            what: ForbiddenKind::Features(on),
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.krate, &a.via, &a.to).cmp(&(&b.krate, &b.via, &b.to)));
    out.dedup();
    Ok(out)
}

pub fn check(config: &LayerConfig, crates: &[Crate], edges: &[Edge]) -> Result<Report> {
    let mut layer_names = BTreeSet::new();
    for layer in &config.layers {
        if !layer_names.insert(layer.name.as_str()) {
            bail!("layer `{}` is defined twice", layer.name);
        }
    }
    for layer in &config.layers {
        for target in &layer.may_depend_on {
            if !layer_names.contains(target.as_str()) {
                bail!(
                    "layer `{}` may_depend_on names unknown layer `{target}`",
                    layer.name
                );
            }
        }
    }

    let ignore_paths = compile(&config.ignore)?;
    let layer_paths = config
        .layers
        .iter()
        .map(|layer| compile(&layer.paths))
        .collect::<Result<Vec<_>>>()?;

    let mut report = Report::default();
    for path in ignore_paths.iter().chain(layer_paths.iter().flatten()) {
        let literal = !path.source.contains(['*', '?', '[']);
        if literal && !crates.iter().any(|krate| krate.path == path.source) {
            report.unmatched_paths.push(path.source.to_owned());
        }
    }
    for layer in &config.layers {
        for other in &layer.overrides {
            if !layer_names.contains(other.as_str()) {
                bail!("layer `{}` overrides unknown layer `{other}`", layer.name);
            }
        }
    }

    let (layer_of, ignored, unassigned) = assign(config, crates)?;
    report.unassigned = unassigned;

    let mut allows: BTreeMap<(&str, &str), &Allow> = BTreeMap::new();
    for allow in &config.allows {
        if allows
            .insert((allow.from.as_str(), allow.to.as_str()), allow)
            .is_some()
        {
            bail!("[[allow]] {} -> {} is listed twice", allow.from, allow.to);
        }
    }
    let mut used_allows = BTreeSet::new();

    for edge in edges {
        if ignored.contains(&edge.from) || ignored.contains(&edge.to) {
            continue;
        }
        let (Some(from_layer), Some(to_layer)) = (layer_of.get(&edge.from), layer_of.get(&edge.to))
        else {
            continue;
        };
        let violates = match edge.kind {
            EdgeKind::DevOnly => false,
            EdgeKind::Normal if to_layer.dev_only => from_layer.name != to_layer.name,
            EdgeKind::Normal => {
                !from_layer.may_depend_on.contains(&to_layer.name)
                    && !from_layer.may_depend_on_packages.contains(&edge.to)
            }
        };
        if !violates {
            continue;
        }
        let violation = Violation {
            from: edge.from.clone(),
            from_layer: from_layer.name.clone(),
            to: edge.to.clone(),
            to_layer: to_layer.name.clone(),
            kind: edge.kind,
        };
        let key = (edge.from.as_str(), edge.to.as_str());
        if allows.contains_key(&key) {
            used_allows.insert(key);
            report.allowed.push(violation);
        } else {
            report.violations.push(violation);
        }
    }

    report.stale_allows = config
        .allows
        .iter()
        .filter(|allow| !used_allows.contains(&(allow.from.as_str(), allow.to.as_str())))
        .cloned()
        .collect();
    Ok(report)
}

/// Reads the config, checks every workspace edge and prints the report.
/// Fails on config errors and on anything the report lists.
pub fn run(graph: &PackageGraph) -> Result<()> {
    let workspace = graph.workspace();
    let root = workspace.root();
    let config_path = root.join(CONFIG_REL);
    let contents =
        std::fs::read_to_string(&config_path).with_context(|| format!("reading {config_path}"))?;
    let config: LayerConfig =
        toml::from_str(&contents).with_context(|| format!("parsing {config_path}"))?;

    let mut crates = Vec::new();
    let mut edges = Vec::new();
    for package in workspace.iter() {
        let dir = package
            .manifest_path()
            .parent()
            .with_context(|| format!("manifest {} has no parent", package.manifest_path()))?;
        crates.push(Crate {
            name: package.name().to_owned(),
            path: dir
                .strip_prefix(root)
                .with_context(|| format!("{dir} is outside the workspace root"))?
                .as_str()
                .to_owned(),
        });
        for link in package.direct_links() {
            if !link.to().in_workspace() {
                continue;
            }
            edges.push(Edge {
                from: package.name().to_owned(),
                to: link.to().name().to_owned(),
                kind: if link.dev_only() {
                    EdgeKind::DevOnly
                } else {
                    EdgeKind::Normal
                },
            });
        }
    }
    edges.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    let mut report = check(&config, &crates, &edges)?;
    let reaches = resolve_reaches(graph, &config, &crates)?;
    report.forbidden = check_forbidden(&config, &crates, &reaches)?;
    println!(
        "layer check ({CONFIG_REL}): {} new violations, {} allowed, {} stale [[allow]] entries, {} unassigned crates, {} layer paths matching no crate, {} forbidden dependencies",
        report.violations.len(),
        report.allowed.len(),
        report.stale_allows.len(),
        report.unassigned.len(),
        report.unmatched_paths.len(),
        report.forbidden.len(),
    );
    for violation in &report.violations {
        println!(
            "  violation: {} ({}) -> {} ({}): `{}` may not depend on `{}`; fix the edge, or add an [[allow]] with a reason to {CONFIG_REL}",
            violation.from,
            violation.from_layer,
            violation.to,
            violation.to_layer,
            violation.from_layer,
            violation.to_layer,
        );
    }
    for allow in &report.stale_allows {
        println!(
            "  stale allow: {} -> {} no longer violates; delete it from {CONFIG_REL}",
            allow.from, allow.to
        );
    }
    for name in &report.unassigned {
        println!("  unassigned: {name} matches no layer path; add its directory to a layer");
    }
    for forbidden in &report.forbidden {
        let via = if forbidden.via == forbidden.krate {
            String::new()
        } else {
            format!(" through {}", forbidden.via)
        };
        match &forbidden.what {
            ForbiddenKind::Package => println!(
                "  forbidden: {} reaches {}{via}: I/O stays out of the core; move the code using it to the outbound crate behind a port",
                forbidden.krate, forbidden.to
            ),
            ForbiddenKind::Features(features) => println!(
                "  forbidden: {} turns on {} features {features:?}{via}: I/O stays out of the core",
                forbidden.krate, forbidden.to
            ),
            ForbiddenKind::Facade { core } => println!(
                "  forbidden: {} depends on the facade {}{via}: depend on {core}",
                forbidden.krate, forbidden.to
            ),
        }
    }
    for path in &report.unmatched_paths {
        println!("  unmatched path: {path} matches no crate; remove or update it");
    }
    if !report.is_clean() {
        bail!("layer check failed; see the report above and docs/development/rust.md#crate-layers");
    }
    Ok(())
}

/// For each crate of a layer with a `forbid` table: the normal and build
/// links that are on when it is built alone with all its features, following
/// only workspace crates of the layers its table names (and never the
/// ignored workspace-hack, which pins everything), and the features each
/// external package ends up with.
fn resolve_reaches(
    graph: &PackageGraph,
    config: &LayerConfig,
    crates: &[Crate],
) -> Result<BTreeMap<String, Reach>> {
    let (_, ignored, _) = assign(config, crates)?;
    let mut reaches = BTreeMap::new();
    for (root, _, through) in forbid_roots(config, crates)? {
        let package = graph
            .workspace()
            .member_by_name(&root)
            .with_context(|| format!("no workspace member {root}"))?;
        let set = graph
            .query_forward([package.id()])
            .with_context(|| format!("querying {root}"))?
            .to_feature_query(StandardFeatures::All)
            .resolve_with_fn(|_, link| {
                let from = link.from().package();
                let to = link.to().package();
                !link.dev_only()
                    && from.in_workspace()
                    && (from.name() == root || through.contains(from.name()))
                    && !ignored.contains(to.name())
            });
        let mut reach = Reach::default();
        for link in set.conditional_links(DependencyDirection::Forward) {
            let from = link.from().package();
            let to = link.to().package();
            if link.dev_only() || from.id() == to.id() || !from.in_workspace() {
                continue;
            }
            reach.links.push(ActiveLink {
                from: from.name().to_owned(),
                to: to.name().to_owned(),
                to_in_workspace: to.in_workspace(),
            });
        }
        reach
            .links
            .sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
        reach.links.dedup();
        for external in set
            .to_package_set()
            .packages(DependencyDirection::Forward)
            .filter(|p| !p.in_workspace())
        {
            if let Some(features) = set
                .features_for(external.id())
                .with_context(|| format!("features of {}", external.name()))?
            {
                reach
                    .features
                    .entry(external.name().to_owned())
                    .or_default()
                    .extend(features.named_features().map(str::to_owned));
            }
        }
        reaches.insert(root, reach);
    }
    Ok(reaches)
}

#[cfg(test)]
mod test;
