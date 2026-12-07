use super::*;

const LOCAL_TOML: &str = r#"# comment kept
[[client]]
id = "macro-local"
status = "active"
offline = true
require_par_dpop = true
redirect_uris = ["http://localhost:3000/app/connectors/callback"]
event_endpoint = "http://localhost:8101/cognition/connectors/events"
keys = [{ kid = "old", kty = "EC", crv = "P-256", x = "a", y = "b" }]

[[client]]
id = "cli-local"
status = "active"
redirect_uris = ["http://127.0.0.1:18090/connected"]
keys = [{ kid = "cli", kty = "EC", crv = "P-256", x = "c", y = "d" }]
"#;

#[test]
fn only_macro_local_is_registered_for_the_stack() {
    let key = SigningKey::from_slice(&[7; 32]).unwrap();
    let written = clients_toml(
        LOCAL_TOML,
        "https://box:20090/app/connectors/callback",
        public_jwk(&key, "test-local-macro-a"),
    )
    .unwrap();
    let parsed: toml_edit::DocumentMut = written.parse().unwrap();
    let clients = parsed["client"].as_array_of_tables().unwrap();
    let macro_local = clients.get(0).unwrap();
    assert_eq!(
        macro_local["redirect_uris"]
            .as_array()
            .unwrap()
            .get(0)
            .unwrap()
            .as_str(),
        Some("https://box:20090/app/connectors/callback")
    );
    assert!(macro_local.get("event_endpoint").is_none());
    let keys = macro_local["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 1);
    assert!(written.contains("test-local-macro-a"));
    assert!(!written.contains(r#"kid = "old""#));
    // Everything else stays.
    assert!(written.contains("# comment kept"));
    assert!(written.contains(r#"kid = "cli""#));
}

#[test]
fn a_checkout_without_macro_local_is_refused() {
    let key = SigningKey::from_slice(&[7; 32]).unwrap();
    assert!(
        clients_toml(
            "[[client]]\nid = \"cli-local\"\n",
            "x",
            public_jwk(&key, "k")
        )
        .is_err()
    );
}

#[test]
fn the_client_config_is_swapped_in_after_the_source() {
    let dockerfile = "FROM rust AS builder\nWORKDIR /app\nCOPY . .\nRUN cargo build\n";
    let swapped = swap_client_config(dockerfile).unwrap();
    assert_eq!(
        swapped,
        "FROM rust AS builder\nWORKDIR /app\nCOPY . .\nCOPY --from=macroclients local.toml config/clients/local.toml\nRUN cargo build\n"
    );
    assert!(swap_client_config("FROM rust\n").is_err());
}

#[test]
fn only_a_local_stack_given_a_checkout_runs_the_connector() {
    let mut env = defaults();
    assert_eq!(checkout(Mode::Local, &env), None);
    env.insert(CHECKOUT_VAR.to_owned(), "/src/connect".to_owned());
    assert_eq!(
        checkout(Mode::Local, &env),
        Some(PathBuf::from("/src/connect"))
    );
    assert_eq!(checkout(Mode::Dev, &env), None);
}
