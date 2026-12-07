//! Every suite's macro lists exactly its module's cases.

use std::collections::BTreeSet;

/// The suites, each with its module's source.
const SUITES: [(&str, &str); 10] = [
    ("flows", include_str!("flows.rs")),
    ("caller", include_str!("caller.rs")),
    ("security", include_str!("security.rs")),
    ("concurrency", include_str!("concurrency.rs")),
    ("properties", include_str!("properties.rs")),
    ("housekeeping", include_str!("housekeeping.rs")),
    ("urls", include_str!("urls.rs")),
    ("definitions", include_str!("definitions.rs")),
    ("live_definitions", include_str!("live_definitions.rs")),
    ("live_urls", include_str!("live_urls.rs")),
];

const MACROS: &str = include_str!("../suites.rs");

/// The cases a module defines: its `pub` functions taking the implementation.
fn defined(source: &str) -> BTreeSet<String> {
    let case =
        regex::Regex::new(r"(?m)^pub (?:async )?fn (\w+)\(\s*imp: &dyn Implementation,?\s*\)")
            .unwrap_or_else(|e| panic!("{e}"));
    case.captures_iter(source)
        .map(|c| c[1].to_owned())
        .collect()
}

/// The cases the suite's macro lists.
fn listed(suite: &str) -> BTreeSet<String> {
    let start = format!("$crate::__suite_cases! {{ $imp; {suite};");
    let at = MACROS
        .find(&start)
        .unwrap_or_else(|| panic!("no macro lists the {suite} suite"));
    let list = &MACROS[at + start.len()..];
    let list = &list[..list.find('}').unwrap_or(list.len())];
    let entry = regex::Regex::new(r"\b(?:async|fn) (\w+),").unwrap_or_else(|e| panic!("{e}"));
    entry.captures_iter(list).map(|c| c[1].to_owned()).collect()
}

#[test]
fn every_suites_macro_lists_exactly_its_cases() {
    for (suite, source) in SUITES {
        let defined = defined(source);
        assert!(!defined.is_empty(), "{suite} has no cases");
        assert_eq!(
            listed(suite),
            defined,
            "{suite}: the macro and the module differ"
        );
    }
}

#[test]
fn fixture_check_every_mode_has_a_journey_case() {
    let names: Vec<&str> = crate::modes::all().iter().map(|m| m.name).collect();
    assert_eq!(
        names,
        super::flows::JOURNEY_MODES,
        "add the new mode's journey case to suites::flows"
    );
}

#[test]
fn fixture_check_url_fixtures_name_their_own_host() {
    use super::urls::fixture;
    use crate::world::{CALLBACK_PATH, CLIENT_METADATA_PATH, ORIGINS};
    for origin in ORIGINS {
        let callback = fixture(origin, "callback.txt");
        let client_id = fixture(origin, "client_id.txt");
        assert_eq!(callback, format!("{origin}{CALLBACK_PATH}"));
        assert_eq!(client_id, format!("{origin}{CLIENT_METADATA_PATH}"));
        let doc: serde_json::Value =
            serde_json::from_str(&fixture(origin, "client-metadata.json")).expect("JSON");
        assert_eq!(doc["client_id"], client_id.as_str());
        assert_eq!(doc["redirect_uris"], serde_json::json!([callback]));
        assert_eq!(doc["client_name"], "Macro Connect");
        assert_eq!(doc["token_endpoint_auth_method"], "none");
        assert!(doc.get("logo_uri").is_none(), "no logo, as today");
    }
}

#[test]
fn fixture_check_every_definition_parses_and_is_named_by_its_id() {
    let defs =
        crate::defs::load_dir(&crate::defs::fixtures_dir()).unwrap_or_else(|e| panic!("{e}"));
    assert!(defs.len() >= 3, "notion, slack and shopify at least");
    for (path, def) in &defs {
        let stem = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        assert_eq!(def.id.0, stem, "{}", path.display());
    }
}
