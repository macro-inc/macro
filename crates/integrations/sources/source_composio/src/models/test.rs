use super::*;

#[test]
fn composio_ids_are_one_safe_segment() {
    for valid in ["ca_AbC-123", "trs_x", "notion"] {
        assert!(ComposioId::parse(valid).is_ok(), "{valid}");
    }
    for invalid in ["", "ca/1", "ca 1", "ca%2F1", "ca?1", "..", &"a".repeat(129)] {
        assert!(ComposioId::parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn the_user_id_names_the_environment() {
    let user = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();

    assert_eq!(
        ComposioUserId::new("dev", &user).as_str(),
        "dev:macro|owner@example.com"
    );
}

#[test]
fn only_an_active_or_connecting_account_has_a_working_grant() {
    let status =
        |text: &str| -> AccountStatus { serde_json::from_str(&format!("\"{text}\"")).unwrap() };

    assert_eq!(status("ACTIVE").grant(), GrantState::Working);
    assert_eq!(status("INITIATED").grant(), GrantState::Working);
    assert_eq!(status("SOMETHING_NEW"), AccountStatus::Unknown);
    assert_eq!(status("SOMETHING_NEW").grant(), GrantState::Working);
    for dead in ["FAILED", "EXPIRED", "INACTIVE", "REVOKED"] {
        assert_eq!(status(dead).grant(), GrantState::Dead, "{dead}");
    }
}

#[test]
fn a_connect_link_never_prints_its_url() {
    let link = ConnectLink {
        redirect_url: Url::parse("https://connect.composio.dev/link/lk_secret").unwrap(),
        expires_at: "2026-12-09T12:00:00Z".to_owned(),
        connected_account_id: None,
    };

    assert!(!format!("{link:?}").contains("lk_secret"));
}

/// Every alias here points at an app id Macro ships.
#[test]
fn every_alias_is_a_shipped_app_id() {
    let ids = integrations_outbound::hosted_apps::MacroAppIds::load().unwrap();
    for (vendor, macro_id) in super::TOOLKIT_APPS {
        let app = integrations_core::models::ConnectorId::parse(macro_id).unwrap();
        assert!(
            ids.ships(&app),
            "{vendor}'s alias {macro_id} is not a shipped app id"
        );
    }
}
