//! Repository inputs that can change the built web application artifact.

use xtask_paths::RepoGlob;

/// Shared by web checks and preview builds so a cache-WASM, fold-WASM,
/// SQL-WASM, natural-time-WASM, or shared-package change cannot be tested
/// without being built (or built without being tested). The push-to-main dev
/// deploy is not path-gated at all — see [`crate::workflows::deploy_on_push`]
/// for why.
pub const WEB_ARTIFACT_PATHS: &[RepoGlob<'static>] = &[
    RepoGlob::new("package.json"),
    RepoGlob::new("bun.lock"),
    RepoGlob::new("apps/web/**"),
    RepoGlob::new("packages/**"),
    RepoGlob::new("tooling/icons/**"),
    RepoGlob::new("crates/ai/folds/agent_fold/**"),
    RepoGlob::new("crates/ai/folds/agent_fold_wasm/**"),
    RepoGlob::new("crates/ai/sessions/agent_runtime_protocol/**"),
    RepoGlob::new("crates/local_cache/cache_core/**"),
    RepoGlob::new("crates/local_cache/cache_schema/**"),
    RepoGlob::new("crates/local_cache/cache_turso/**"),
    RepoGlob::new("crates/local_cache/cache_wasm/**"),
    RepoGlob::new("crates/local_cache/turso_opfs/**"),
    RepoGlob::new("crates/databases/database_sql/database_sql_engine/**"),
    RepoGlob::new("crates/databases/database_sql/database_sql_wasm/**"),
    RepoGlob::new("crates/types/primitives/filter_ast/**"),
    RepoGlob::new("crates/search/item_filters/**"),
    RepoGlob::new("crates/types/primitives/natural_time/**"),
    RepoGlob::new("crates/passwords/import/password_import/**"),
    RepoGlob::new("crates/passwords/import/password_import_wasm/**"),
    RepoGlob::new("static_assets/schema.graphql"),
    // `apps/web/tsconfig.json` includes it and the app imports it.
    RepoGlob::new("crates/ai/sessions/agent_harness/core/sandbox_sizes.json"),
    RepoGlob::new("Cargo.toml"),
    RepoGlob::new("Cargo.lock"),
    RepoGlob::new("rust-toolchain.toml"),
];

/// The workspace manifests and toolchain, which change the web artifact only
/// through the wasm packages it compiles. Typecheck and Biome compile none (the
/// wasm types are mirrored in TypeScript), so these never change their result.
pub const RUST_BUILD_PATHS: &[RepoGlob<'static>] = &[
    RepoGlob::new("Cargo.toml"),
    RepoGlob::new("Cargo.lock"),
    RepoGlob::new("rust-toolchain.toml"),
];

/// Render the shared paths as a YAML sequence at the requested indentation.
pub fn yaml_list(indent: &str) -> String {
    render(WEB_ARTIFACT_PATHS.iter(), indent)
}

/// [`yaml_list`] without [`RUST_BUILD_PATHS`]: the inputs of the checks that
/// read the web sources but build no wasm.
pub fn yaml_list_without_rust_build(indent: &str) -> String {
    render(
        WEB_ARTIFACT_PATHS
            .iter()
            .filter(|path| !RUST_BUILD_PATHS.contains(path)),
        indent,
    )
}

fn render<'a>(paths: impl Iterator<Item = &'a RepoGlob<'static>>, indent: &str) -> String {
    paths
        .map(|path| format!("{indent}- '{}'\n", path.as_str()))
        .collect()
}
