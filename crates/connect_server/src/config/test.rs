use std::{collections::BTreeMap, fs};

use connect_registry::{App, all_apps};
use connect_vendor_mock::manifest::{Manifest, MockedApp};
use macro_config::MacroConfigError;
use serde_json::{Value, json};

use super::{Config, ConfigError, ConnectEnv, legacy_lookup, uses_own_app};

const WRAPPING_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn apps() -> &'static [App] {
    all_apps().unwrap()
}

/// Every app that needs Connect's own OAuth app.
fn own_app_ids() -> Vec<String> {
    apps()
        .iter()
        .filter(|app| uses_own_app(app))
        .map(|app| app.id.as_str().to_owned())
        .collect()
}

/// `CONNECT_OWN_APP_CREDENTIALS` for `ids`, each id and secret marked with
/// `tag`.
fn credentials(ids: &[String], tag: &str) -> String {
    let map: serde_json::Map<String, Value> = ids
        .iter()
        .map(|id| {
            (
                id.clone(),
                json!({"client_id": format!("{tag}-{id}-id"), "client_secret": format!("{tag}-{id}-secret")}),
            )
        })
        .collect();
    Value::Object(map).to_string()
}

/// The required keys plus `extra`, read the way `load` reads them.
fn env(extra: Value) -> ConnectEnv {
    let mut keys = json!({
        "CONNECT_PUBLIC_URL": "https://connect.example/",
        "DATABASE_URL": "postgres://connect@127.0.0.1/connect",
        "CONNECT_LOCAL_WRAPPING_KEY": WRAPPING_KEY,
    });
    for (key, value) in extra.as_object().unwrap() {
        keys[key] = value.clone();
    }
    serde_json::from_value(keys).unwrap()
}

/// The legacy per-app keys for `ids`, each marked with `tag`.
fn legacy(ids: &[String], tag: &str) -> impl Fn(&str) -> Option<String> {
    let keys: BTreeMap<String, String> = ids
        .iter()
        .flat_map(|id| {
            let prefix = id.to_ascii_uppercase();
            [
                (format!("{prefix}_CLIENT_ID"), format!("{tag}-{id}-id")),
                (
                    format!("{prefix}_CLIENT_SECRET"),
                    format!("{tag}-{id}-secret"),
                ),
            ]
        })
        .collect();
    move |key| keys.get(key).cloned()
}

fn error(result: Result<Config, ConfigError>) -> String {
    result.err().expect("config should be refused").to_string()
}

fn assert_credentials(config: &Config, id: &str, tag: &str) {
    let client = &config.own_apps[id];
    assert_eq!(client.id, format!("{tag}-{id}-id"));
    assert_eq!(
        client.secret.as_deref().map(String::as_str),
        Some(format!("{tag}-{id}-secret").as_str())
    );
}

#[test]
fn own_app_credentials_come_from_the_one_key() {
    let ids = own_app_ids();
    assert!(!ids.is_empty());
    let config = Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": credentials(&ids, "new")})),
        apps(),
        |_| None,
    )
    .ok()
    .unwrap();
    assert_eq!(config.own_apps.len(), ids.len());
    for id in &ids {
        assert_credentials(&config, id, "new");
    }
}

#[test]
fn the_one_key_wins_over_the_old_keys() {
    let ids = own_app_ids();
    let config = Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": credentials(&ids, "new")})),
        apps(),
        legacy(&ids, "old"),
    )
    .ok()
    .unwrap();
    for id in &ids {
        assert_credentials(&config, id, "new");
    }
}

#[test]
fn an_app_missing_from_the_one_key_falls_back_to_its_old_keys() {
    let ids = own_app_ids();
    let (first, rest) = ids.split_first().unwrap();
    let config = Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": credentials(rest, "new")})),
        apps(),
        legacy(std::slice::from_ref(first), "old"),
    )
    .ok()
    .unwrap();
    assert_credentials(&config, first, "old");
    for id in rest {
        assert_credentials(&config, id, "new");
    }
    // Without the one key, or with it empty, every app reads its old keys.
    for extra in [json!({}), json!({"CONNECT_OWN_APP_CREDENTIALS": ""})] {
        let config = Config::from_env(env(extra), apps(), legacy(&ids, "old"))
            .ok()
            .unwrap();
        for id in &ids {
            assert_credentials(&config, id, "old");
        }
    }
}

#[test]
fn credentials_missing_from_both_name_no_value() {
    let ids = own_app_ids();
    assert_eq!(
        error(Config::from_env(
            env(json!({"CONNECT_OWN_APP_CREDENTIALS": credentials(&ids[1..], "new")})),
            apps(),
            |_| None,
        )),
        "invalid config value: own-app client credentials"
    );
    let empty = format!(
        r#"{{"{}": {{"client_id": "", "client_secret": "x"}}}}"#,
        ids[0]
    );
    assert_eq!(
        error(Config::from_env(
            env(json!({"CONNECT_OWN_APP_CREDENTIALS": empty})),
            apps(),
            legacy(&ids, "old"),
        )),
        "invalid config value: own-app client credentials"
    );
    let malformed = error(Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": r#"{"github": {"client_secret": "sekrit"}"#})),
        apps(),
        legacy(&ids, "old"),
    ));
    assert_eq!(
        malformed,
        "invalid config value: CONNECT_OWN_APP_CREDENTIALS"
    );
    assert!(!malformed.contains("sekrit"));
}

#[test]
fn mock_mode_needs_no_own_app_keys_and_still_refuses_kms() {
    let path = std::env::temp_dir().join(format!(
        "connect-config-mocks-{}.json",
        uuid::Uuid::now_v7()
    ));
    let origin = "http://127.0.0.1:18182";
    let manifest = Manifest {
        apps: BTreeMap::from([(
            "notion".to_owned(),
            MockedApp {
                origin: origin.to_owned(),
                mcp_url: format!("{origin}/mcp"),
                authorization_url: format!("{origin}/authorize"),
                token_url: format!("{origin}/token"),
                revocation_url: format!("{origin}/revoke"),
                api_only: false,
                control: format!("{origin}/__mock"),
                api_key: None,
            },
        )]),
    };
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let mocks = path.to_str().unwrap();
    let local = "http://127.0.0.1:18085/";
    let no_legacy = |key: &str| -> Option<String> { panic!("mock mode read {key}") };

    let config = Config::from_env(
        env(json!({"CONNECT_VENDOR_MOCKS": mocks, "CONNECT_PUBLIC_URL": local})),
        apps(),
        no_legacy,
    )
    .ok()
    .unwrap();
    assert_eq!(config.apps.len(), 1);
    assert_eq!(
        error(Config::from_env(
            env(json!({
                "CONNECT_VENDOR_MOCKS": mocks,
                "CONNECT_PUBLIC_URL": local,
                "CONNECT_KMS_KEY_ID": "key",
            })),
            apps(),
            no_legacy,
        )),
        "invalid config value: CONNECT_KMS_KEY_ID"
    );
    assert_eq!(
        error(Config::from_env(
            env(json!({"CONNECT_VENDOR_MOCKS": mocks})),
            apps(),
            no_legacy,
        )),
        "invalid config value: CONNECT_PUBLIC_URL"
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn a_missing_required_key_names_it() {
    assert_eq!(
        ConfigError::from(MacroConfigError::MissingRequiredValue("CONNECT_PUBLIC_URL")).to_string(),
        "missing required config value: CONNECT_PUBLIC_URL"
    );
    let missing = serde_json::from_value::<ConnectEnv>(json!({"DATABASE_URL": "postgres://x"}));
    assert!(missing.is_err());
}

#[test]
fn every_key_infra_writes_is_read() {
    let keys = [
        "DATABASE_URL",
        "CONNECT_KMS_KEY_ID",
        "CONNECT_PUBLIC_URL",
        "CONNECT_LEGACY_PUBLIC_URL",
        "CONNECT_LEGACY_CALLBACK_APPS",
        "CONNECT_CUSTOMERS",
        "CONNECT_OPERATOR_KEY_HASHES",
        "CONNECT_ADMIN_TOTP_SECRET",
        "CONNECT_SIGNUP_DAILY_LIMIT",
        "CONNECT_WHOLE_GRANTS_SHARED_WITH",
        "CONNECT_PREVIEW_APPS",
        "CONNECT_ADMIN_EMAIL_FROM",
        "CONNECT_OWN_APP_CREDENTIALS",
        "CONNECT_LOCAL_WRAPPING_KEY",
        "CONNECT_VENDOR_MOCKS",
    ];
    let mut all: serde_json::Map<String, Value> = keys
        .iter()
        .map(|key| ((*key).to_owned(), json!(format!("{key}-value"))))
        .collect();
    // `APP_SECRETS_JSON` holds text; `macro_config` parses it as the field's
    // type, as serde_json does this number.
    all.insert("PORT".to_owned(), json!(18085));
    let env: ConnectEnv = serde_json::from_value(Value::Object(all.clone())).unwrap();
    assert_eq!(env.port, 18085);
    assert_eq!(env.database_url, "DATABASE_URL-value");
    assert_eq!(
        env.connect_whole_grants_shared_with.as_deref(),
        Some("CONNECT_WHOLE_GRANTS_SHARED_WITH-value")
    );
    assert_eq!(
        env.connect_own_app_credentials.as_deref(),
        Some("CONNECT_OWN_APP_CREDENTIALS-value")
    );
    // A key no field reads is refused, so a renamed field fails here.
    all.insert("CONNECT_NOT_A_KEY".to_owned(), json!("x"));
    assert!(serde_json::from_value::<ConnectEnv>(Value::Object(all)).is_err());
}

#[test]
fn old_keys_come_only_from_app_secrets_json_when_it_is_present() {
    let lookup = legacy_lookup(Some(
        json!({"GITHUB_CLIENT_ID": "from-secrets", "PORT": 8080}).to_string(),
    ));
    assert_eq!(lookup("GITHUB_CLIENT_ID").as_deref(), Some("from-secrets"));
    assert_eq!(lookup("PORT").as_deref(), Some("8080"));
    // Never the process environment: `PATH` is set in every test process.
    assert_eq!(lookup("PATH"), None);
}

#[test]
fn retired_clients_come_from_the_one_key_or_the_old_keys() {
    let ids = own_app_ids();
    let docs = "google_docs".to_owned();
    assert!(ids.contains(&docs));
    let mut one_key: Value = serde_json::from_str(&credentials(&ids, "new")).unwrap();
    one_key[&docs]["retired"] = json!([{"client_id": "old-id", "client_secret": "old-secret"}]);
    let config = Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": one_key.to_string()})),
        apps(),
        |_| None,
    )
    .ok()
    .unwrap();
    assert_credentials(&config, &docs, "new");
    assert_eq!(config.retired_own_apps.len(), 1);
    let retired = &config.retired_own_apps[&docs];
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].id, "old-id");
    assert_eq!(
        retired[0].secret.as_deref().map(String::as_str),
        Some("old-secret")
    );

    // An image's per-app key, for a stack that hasn't written the one key.
    let old_keys = legacy(&ids, "old");
    let config = Config::from_env(env(json!({})), apps(), |key: &str| {
        (key == "GOOGLE_DOCS_RETIRED_CLIENTS")
            .then(|| r#"[{"id":"older-id","secret":"older-secret"}]"#.to_owned())
            .or_else(|| old_keys(key))
    })
    .ok()
    .unwrap();
    assert_eq!(config.retired_own_apps[&docs][0].id, "older-id");

    // An app in the one key never reads an old key, even with no `retired`.
    let config = Config::from_env(
        env(json!({"CONNECT_OWN_APP_CREDENTIALS": credentials(&ids, "new")})),
        apps(),
        |key: &str| {
            (key == "GOOGLE_DOCS_RETIRED_CLIENTS")
                .then(|| r#"[{"id":"older-id","secret":"older-secret"}]"#.to_owned())
        },
    )
    .ok()
    .unwrap();
    assert!(config.retired_own_apps.is_empty());

    // A retired client with a field missing stops startup.
    one_key[&docs]["retired"] = json!([{"client_id": "old-id"}]);
    assert_eq!(
        error(Config::from_env(
            env(json!({"CONNECT_OWN_APP_CREDENTIALS": one_key.to_string()})),
            apps(),
            |_| None,
        )),
        "invalid config value: CONNECT_OWN_APP_CREDENTIALS"
    );
}
