//! Reading provider definition files.

use std::path::{Path, PathBuf};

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
