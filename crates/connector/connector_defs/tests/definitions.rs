//! Every definition in `definitions/` loads, maps from a Connect row, and
//! runs the conformance journey against a vendor built from itself (the
//! generic suite [`connector_testkit::suites::live_definitions`], here in
//! process). The catalog's check of them is `tests/catalog.rs`.
//!
//! All green: every definition parses, maps from a Connect row, passes the
//! catalog's check, and passes its journey (own-client MCP servers,
//! Zendesk's per-account server and every hook included).

use std::collections::BTreeSet;

use connector_core::provider_def::ProviderDef;
use connector_testkit::world::InProcess;

connector_testkit::live_definitions_suite!(InProcess);

/// Macro Connect's apps with `status = "live"` at macro-connect 30d466b.
const LIVE_APPS: usize = 56;
/// The definitions they became (GAPS.md: Datadog's sites, Granola's key).
const DEFINITIONS: usize = 64;

fn all() -> Vec<ProviderDef> {
    connector_defs::definitions().unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn every_definition_parses_and_is_named_by_its_id() {
    let defs = all();
    assert_eq!(defs.len(), DEFINITIONS, "one file per provider");
    for ((stem, _), def) in connector_defs::files().iter().zip(&defs) {
        assert_eq!(def.id.0, *stem, "definitions/{stem}.yaml");
        assert!(
            def.id
                .0
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "{stem}: a provider ID is lowercase letters, digits and dashes"
        );
    }
}

#[test]
fn every_live_connect_app_maps_to_a_definition() {
    let defs = all();
    let ids: BTreeSet<&str> = defs.iter().map(|d| d.id.0.as_str()).collect();
    let apps = connector_defs::connect_apps().unwrap_or_else(|e| panic!("{e}"));
    let registry: BTreeSet<&str> = apps
        .iter()
        .map(|a| a.app_id.as_str())
        .filter(|a| !a.contains(':'))
        .collect();
    assert_eq!(registry.len(), LIVE_APPS, "{registry:?}");
    let api_rows: Vec<&str> = apps
        .iter()
        .map(|a| a.app_id.as_str())
        .filter(|a| a.ends_with(":api"))
        .collect();
    assert_eq!(api_rows, ["jira:api", "notion:api"]);
    for app in &apps {
        assert!(
            ids.contains(app.provider.0.as_str()),
            "{}: {}",
            app.app_id,
            app.provider.0
        );
    }
    // Every definition is some row's provider (or a key beside one), or a
    // Datadog site no row has used yet.
    let used: BTreeSet<&str> = apps
        .iter()
        .flat_map(|a| std::iter::once(&a.provider).chain(a.api_key_provider.as_ref()))
        .map(|p| p.0.as_str())
        .collect();
    let unused: Vec<&&str> = ids.difference(&used).collect();
    assert!(
        unused.is_empty(),
        "definitions no Connect row maps to: {unused:?}"
    );
}
