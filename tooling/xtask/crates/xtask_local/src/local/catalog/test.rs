use super::*;

fn seeded() -> Value {
    json!({
        "sources": [
            {"source": "macro_connect", "status": "healthy"},
            {"source": "nango", "status": "deprecating"},
            {"source": "composio", "status": "deprecating"},
        ],
        "integrations": [
            {"integration": "fake-mcp", "source": "macro_connect", "status": "deprecating"},
        ],
    })
}

fn keys(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_stack_with_the_connector_serves_its_fake_app() {
    assert_eq!(
        changes(&seeded(), true, &BTreeMap::new()),
        [Change::Move {
            integration: FAKE_APP.to_owned(),
            source: CONNECTOR_SOURCE.to_owned(),
            source_app: FAKE_APP.to_owned(),
        }]
    );
    assert!(changes(&seeded(), false, &BTreeMap::new()).is_empty());
}

#[test]
fn a_key_in_the_env_turns_its_source_on() {
    let env = keys(&[("NANGO_SECRET_KEY", "secret"), ("COMPOSIO_API_KEY", " ")]);
    assert_eq!(
        changes(&seeded(), false, &env),
        [Change::SourceHealthy {
            source: "nango".to_owned()
        }]
    );
}

#[test]
fn a_change_already_made_is_not_made_again() {
    let done = json!({
        "sources": [{"source": "nango", "status": "healthy"}],
        "integrations": [
            {"integration": "fake-mcp", "source": "macro_connect", "status": "healthy"},
        ],
    });
    let env = keys(&[("NANGO_SECRET_KEY", "secret")]);
    assert!(changes(&done, true, &env).is_empty());
}
