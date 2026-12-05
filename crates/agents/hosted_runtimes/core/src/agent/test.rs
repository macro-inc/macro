use std::collections::BTreeMap;

use super::*;

#[test]
fn env_keys_are_upper_snake_case() {
    assert!(AgentEnvKey::new("MACRO_API_KEY").is_ok());
    assert!(AgentEnvKey::new("OVERRIDE_AUTH_SERVICE_URL2").is_ok());
    assert!(AgentEnvKey::new("macro_api_key").is_err());
    assert!(AgentEnvKey::new("1KEY").is_err());
    assert!(AgentEnvKey::new("KEY=VALUE").is_err());
    assert!(AgentEnvKey::new("").is_err());
}

#[test]
fn env_rejects_values_that_span_lines() {
    let mut values = BTreeMap::new();
    values.insert(
        AgentEnvKey::new("MACRO_API_KEY").unwrap(),
        "mak_abc\nMACRO_GATEWAY=https://evil.example".to_owned(),
    );
    assert!(AgentEnv::new(values).is_err());
}

#[test]
fn env_debug_shows_names_but_not_values() {
    let mut values = BTreeMap::new();
    values.insert(
        AgentEnvKey::new("MACRO_API_KEY").unwrap(),
        "mak_secret_value".to_owned(),
    );
    let env = AgentEnv::new(values).unwrap();
    let debug = format!("{env:?}");
    assert!(debug.contains("MACRO_API_KEY"));
    assert!(!debug.contains("mak_secret_value"));
}

#[test]
fn enrollment_round_trips_through_json() {
    let mut values = BTreeMap::new();
    values.insert(
        AgentEnvKey::new("MACRO_API_KEY").unwrap(),
        "mak_secret_value".to_owned(),
    );
    let enrollment = AgentEnrollment {
        agent_user_id: MacroUserIdStr::try_from("macro|ada-agent@macro.com".to_owned()).unwrap(),
        env: AgentEnv::new(values).unwrap(),
        browser_network_key: None,
    };
    let json = serde_json::to_value(&enrollment).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "agent_user_id": "macro|ada-agent@macro.com",
            "env": {"MACRO_API_KEY": "mak_secret_value"},
        })
    );
    let back: AgentEnrollment = serde_json::from_value(json).unwrap();
    assert_eq!(back, enrollment);
}

/// The browser network key travels beside the environment, never in it: a
/// reader of only `agent_user_id` and `env` (an older harness) never sees
/// it.
#[test]
fn the_browser_network_key_is_a_field_of_its_own() {
    let enrollment = AgentEnrollment {
        agent_user_id: MacroUserIdStr::try_from("macro|ada-agent@macro.com".to_owned()).unwrap(),
        env: AgentEnv::default(),
        browser_network_key: Some(AgentSecret::new("mbn_secret_value".to_owned())),
    };
    let json = serde_json::to_value(&enrollment).unwrap();
    assert_eq!(json["browser_network_key"], "mbn_secret_value");
    assert_eq!(json["env"], serde_json::json!({}));
    assert!(!format!("{enrollment:?}").contains("mbn_secret_value"));

    #[derive(serde::Deserialize)]
    struct OlderReader {
        env: std::collections::BTreeMap<String, String>,
    }
    let older: OlderReader = serde_json::from_value(json).unwrap();
    assert!(older.env.is_empty());
}

/// `agent.deliver` keeps the browser network key out of the agent's file
/// and gives the browser network only what it reads; without a key the
/// browser network gets nothing.
#[test]
fn delivery_gives_the_browser_network_its_key_and_addresses_apart() {
    use teammate_guest_protocol::command::{AgentCommand, Environment};

    let env = AgentEnv::new(BTreeMap::from([
        (
            AgentEnvKey::new("MACRO_API_KEY").unwrap(),
            "mk_agent".to_owned(),
        ),
        (
            AgentEnvKey::new("MACRO_GATEWAY").unwrap(),
            "https://gateway.test".to_owned(),
        ),
        (
            AgentEnvKey::new("MACRO_AGENT_NAME").unwrap(),
            "Ada".to_owned(),
        ),
    ]))
    .unwrap();
    let enrollment = AgentEnrollment {
        agent_user_id: MacroUserIdStr::try_from("macro|ada-agent@macro.com".to_owned()).unwrap(),
        env: env.clone(),
        browser_network_key: Some(AgentSecret::new("mbn_secret_value".to_owned())),
    };

    assert_eq!(
        enrollment.deliver_command(),
        AgentCommand::Deliver {
            environment: Environment(BTreeMap::from([
                ("MACRO_AGENT_NAME".to_owned(), "Ada".to_owned()),
                ("MACRO_API_KEY".to_owned(), "mk_agent".to_owned()),
                (
                    "MACRO_GATEWAY".to_owned(),
                    "https://gateway.test".to_owned()
                ),
            ])),
            browser_network: Environment(BTreeMap::from([
                ("MACRO_API_KEY".to_owned(), "mk_agent".to_owned()),
                (
                    "MACRO_BROWSER_NETWORK_KEY".to_owned(),
                    "mbn_secret_value".to_owned()
                ),
                (
                    "MACRO_GATEWAY".to_owned(),
                    "https://gateway.test".to_owned()
                ),
            ])),
        }
    );

    let without_key = AgentEnrollment {
        browser_network_key: None,
        ..enrollment
    };
    let AgentCommand::Deliver {
        browser_network, ..
    } = without_key.deliver_command()
    else {
        panic!("not a delivery");
    };
    assert_eq!(browser_network, Environment(BTreeMap::new()));
}

#[test]
fn enrollment_rejects_invalid_names_from_json() {
    let json = serde_json::json!({
        "agent_user_id": "macro|ada-agent@macro.com",
        "env": {"PATH;rm": "x"},
    });
    assert!(serde_json::from_value::<AgentEnrollment>(json).is_err());
}

#[tokio::test]
async fn no_agent_enrollment_enrolls_without_an_agent() {
    let issued = NoAgentEnrollment
        .issue(
            ComputerId::new_from_uuid(uuid::Uuid::nil()),
            EnrollmentGeneration::new(1),
        )
        .await;
    assert_eq!(issued, Ok(None));
}
