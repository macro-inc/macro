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
    RepoGlob::new("crates/folds/agent_fold/**"),
    RepoGlob::new("crates/agent_runtime_protocol/**"),
    RepoGlob::new("crates/client/cache-core/**"),
    RepoGlob::new("crates/client/cache-schema/**"),
    RepoGlob::new("crates/client/cache-turso/**"),
    RepoGlob::new("crates/client/cache-wasm/**"),
    RepoGlob::new("crates/client/document_session/**"),
    RepoGlob::new("crates/client/document_session_wasm/**"),
    RepoGlob::new("crates/client/doc_sync_core/**"),
    RepoGlob::new("crates/client/lexical/**"),
    RepoGlob::new("crates/sync_protocol/**"),
    // Path crates the document-session wasm links.
    RepoGlob::new("crates/client/mention_date/**"),
    RepoGlob::new("crates/cowlike/**"),
    RepoGlob::new("crates/document_id/**"),
    RepoGlob::new("crates/lexical_node_id/**"),
    RepoGlob::new("crates/macro_user_id/**"),
    RepoGlob::new("crates/sync_doc_id/**"),
    // Workspace [patch] crates the browser wasm packages compile.
    RepoGlob::new("vendor/loro-editor/**"),
    RepoGlob::new("vendor/regress/**"),
    RepoGlob::new("vendor/chrono-tz/**"),
    RepoGlob::new("crates/client/turso-opfs/**"),
    RepoGlob::new("crates/database_sql/**"),
    RepoGlob::new("crates/filter_ast/**"),
    RepoGlob::new("crates/item_filters/**"),
    RepoGlob::new("crates/natural_time/**"),
    RepoGlob::new("crates/password_import/**"),
    RepoGlob::new("crates/password_import_wasm/**"),
    RepoGlob::new("static_assets/schema.graphql"),
    RepoGlob::new("Cargo.toml"),
    RepoGlob::new("Cargo.lock"),
    RepoGlob::new("rust-toolchain.toml"),
];

/// Render the shared paths as a YAML sequence at the requested indentation.
pub fn yaml_list(indent: &str) -> String {
    WEB_ARTIFACT_PATHS
        .iter()
        .map(|path| format!("{indent}- '{}'\n", path.as_str()))
        .collect()
}
