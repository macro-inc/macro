use super::*;

#[test]
fn an_integration_key_is_plain() {
    assert!(IntegrationKey::parse("microsoft-teams").is_ok());
    assert!(IntegrationKey::parse("Microsoft Teams").is_err());
    assert!(IntegrationKey::parse("").is_err());
}

#[test]
fn tokens_are_never_printed() {
    let session = AgentSession {
        session_id: "s1".to_owned(),
        session_token: "secret-session-token".to_owned(),
        mcp_url: Url::parse("https://api.nango.dev/session/s1/mcp").unwrap(),
        expires_at: Utc::now(),
    };

    assert!(!format!("{session:?}").contains("secret-session-token"));
}

/// Every alias here points at an app id Macro ships.
#[test]
fn every_alias_is_a_shipped_app_id() {
    let ids = integrations_outbound::hosted_apps::MacroAppIds::load().unwrap();
    for (vendor, macro_id) in super::PROVIDER_APPS {
        let app = integrations_core::models::ConnectorId::parse(macro_id).unwrap();
        assert!(
            ids.ships(&app),
            "{vendor}'s alias {macro_id} is not a shipped app id"
        );
    }
}
