use super::*;

#[test]
fn every_embedded_definition_parses_and_is_named_by_its_id() {
    let defs = definitions().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(defs.len(), files().len());
}

#[test]
fn the_app_map_names_only_embedded_providers() {
    let ids: Vec<String> = files().iter().map(|(stem, _)| (*stem).to_owned()).collect();
    let apps = connect_apps().unwrap_or_else(|e| panic!("{e}"));
    for app in &apps {
        for p in std::iter::once(&app.provider).chain(app.api_key_provider.as_ref()) {
            assert!(ids.contains(&p.0), "{}: no definition {}", app.app_id, p.0);
        }
    }
}

#[test]
fn a_row_finds_its_entry_by_tenant_then_without() {
    let apps = connect_apps().unwrap_or_else(|e| panic!("{e}"));
    let provider = |app: &str, tenant: Option<&str>| {
        connect_app(&apps, app, tenant).map(|a| a.provider.0.clone())
    };
    assert_eq!(
        provider("datadog", Some("us5.datadoghq.com")).as_deref(),
        Some("datadog-us5-mcp")
    );
    assert_eq!(provider("datadog", None).as_deref(), Some("datadog-mcp"));
    assert_eq!(
        provider("zendesk", Some("acme")).as_deref(),
        Some("zendesk-mcp")
    );
    assert_eq!(provider("notion:api", None).as_deref(), Some("notion"));
    assert_eq!(provider("nope", None), None);
}
