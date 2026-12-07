//! Reading provider definition files, and resolving aliases.

use std::path::{Path, PathBuf};

use connector_core::model::ProviderId;
use connector_core::provider_def::ProviderDef;

/// Parses one definition (YAML). Unknown fields are refused by the format.
pub fn parse(text: &str) -> Result<ProviderDef, String> {
    serde_yaml::from_str(text).map_err(|e| e.to_string())
}

/// Every `*.yaml` definition in `dir`, sorted by file name, with its path.
/// Fails on the first file that doesn't parse, naming it.
pub fn load_dir(dir: &Path) -> Result<Vec<(PathBuf, ProviderDef)>, String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "yaml"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let def = parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            Ok((p, def))
        })
        .collect()
}

/// The sample definitions the conformance suite runs: `fixtures/definitions`.
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("definitions")
}

/// `def` with every section it leaves out filled from its `alias` parent
/// (itself resolved first, so a chain of aliases works), as the format says:
/// `connect`, `api` and `identify`, and `icon_url`, `scope_descriptions` and
/// `hooks` when the file has none. `id`, `name` and `alias` stay `def`'s own.
/// `all` holds every definition an alias may name (`def` itself may be in it).
///
/// Refuses, naming `def`: an alias that names no definition in `all`, an
/// alias cycle, and a definition without an alias that leaves out
/// `connect`, `api` or `identify`.
pub fn resolve(def: &ProviderDef, all: &[ProviderDef]) -> Result<ProviderDef, String> {
    let chain = chain(def, all)?;
    let mut out = def.clone();
    for parent in &chain[1..] {
        out.connect = out.connect.or_else(|| parent.connect.clone());
        out.api = out.api.or_else(|| parent.api.clone());
        out.identify = out.identify.or_else(|| parent.identify.clone());
        out.icon_url = out.icon_url.or_else(|| parent.icon_url.clone());
        if out.scope_descriptions.is_empty() {
            out.scope_descriptions = parent.scope_descriptions.clone();
        }
        if out.hooks.is_empty() {
            out.hooks = parent.hooks.clone();
        }
    }
    let missing: Vec<&str> = [
        ("connect", out.connect.is_none()),
        ("api", out.api.is_none()),
        ("identify", out.identify.is_none()),
    ]
    .into_iter()
    .filter_map(|(section, absent)| absent.then_some(section))
    .collect();
    if !missing.is_empty() {
        return Err(format!(
            "{}: no {} and no alias to inherit it from",
            def.id.0,
            missing.join(", ")
        ));
    }
    Ok(out)
}

/// The provider whose OAuth app (and so whose provider secrets and vendor)
/// `def` uses: the nearest definition along its alias chain, `def` first,
/// with a `connect` of its own. An alias that inherits `connect` shares its
/// parent's app; one that writes its own has its own. Errors as [`resolve`]
/// does on a broken chain, or when no definition on it has a `connect`.
pub fn app_owner(def: &ProviderDef, all: &[ProviderDef]) -> Result<ProviderId, String> {
    chain(def, all)?
        .into_iter()
        .find(|d| d.connect.is_some())
        .map(|d| d.id.clone())
        .ok_or_else(|| format!("{}: no connect and no alias to inherit it from", def.id.0))
}

/// `def`, then its alias parent, then that one's, to the end of the chain.
fn chain<'a>(def: &'a ProviderDef, all: &'a [ProviderDef]) -> Result<Vec<&'a ProviderDef>, String> {
    let mut chain = vec![def];
    let mut cur = def;
    while let Some(parent) = &cur.alias {
        if chain.iter().any(|d| &d.id == parent) {
            let ids: Vec<&str> = chain
                .iter()
                .map(|d| d.id.0.as_str())
                .chain(std::iter::once(parent.0.as_str()))
                .collect();
            return Err(format!("{}: alias cycle {}", def.id.0, ids.join(" -> ")));
        }
        let from = cur;
        cur = all.iter().find(|d| &d.id == parent).ok_or_else(|| {
            let via = if from.id == def.id {
                String::new()
            } else {
                format!(" (through {})", from.id.0)
            };
            format!(
                "{}: alias `{}` names no definition{via}",
                def.id.0, parent.0
            )
        })?;
        chain.push(cur);
    }
    Ok(chain)
}

#[cfg(test)]
mod test;
