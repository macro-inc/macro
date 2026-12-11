use model_file_type::FileType;
use serde_json::json;

use super::{
    LinkShare, LinkShareState, SharePermissionV2, TeamLinkShareDefault,
    UpdateSharePermissionRequestV2, access_level::AccessLevel,
};

fn share(
    link_share: Option<LinkShare>,
    link_share_access_level: Option<AccessLevel>,
) -> SharePermissionV2 {
    SharePermissionV2 {
        id: String::new(),
        link_share,
        link_share_access_level,
        team_share_access_level: None,
        owner: String::new(),
        channel_share_permissions: None,
    }
}

const TEAM_PUBLIC: Option<TeamLinkShareDefault> =
    Some(TeamLinkShareDefault(Some(LinkShare::Public)));
const TEAM_TEAM: Option<TeamLinkShareDefault> = Some(TeamLinkShareDefault(Some(LinkShare::Team)));
const TEAM_OFF: Option<TeamLinkShareDefault> = Some(TeamLinkShareDefault(None));

#[test]
fn document_constructor_without_team_disables_link_sharing() {
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Md), None),
        share(None, None)
    );
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), None),
        share(None, None)
    );
}

#[test]
fn document_constructor_follows_team_scope_at_the_file_type_level() {
    // Md takes the team scope at Edit.
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Md), TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::Edit))
    );
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Md), TEAM_PUBLIC),
        share(Some(LinkShare::Public), Some(AccessLevel::Edit))
    );
    // Other documents take the team scope at View.
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), TEAM_PUBLIC),
        share(Some(LinkShare::Public), Some(AccessLevel::View))
    );
}

#[test]
fn document_constructor_respects_team_link_share_off() {
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Md), TEAM_OFF),
        share(None, None)
    );
    assert_eq!(
        SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), TEAM_OFF),
        share(None, None)
    );
}

#[test]
fn chat_constructor_without_team_disables_link_sharing() {
    assert_eq!(
        SharePermissionV2::new_chat_share_permission(None),
        share(None, None)
    );
}

#[test]
fn no_entity_is_public_without_a_team_that_chose_public() {
    for team_default in [None, TEAM_TEAM, TEAM_OFF] {
        for permission in [
            SharePermissionV2::new_document_share_permission(Some(FileType::Md), team_default),
            SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), team_default),
            SharePermissionV2::new_document_share_permission(None, team_default),
            SharePermissionV2::new_chat_share_permission(team_default),
            SharePermissionV2::new_project_share_permission(team_default),
            SharePermissionV2::new_initiative_share_permission(team_default),
        ] {
            assert_ne!(permission.link_share, Some(LinkShare::Public));
        }
    }
}

#[test]
fn chat_constructor_follows_team_default() {
    assert_eq!(
        SharePermissionV2::new_chat_share_permission(TEAM_PUBLIC),
        share(Some(LinkShare::Public), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_chat_share_permission(TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_chat_share_permission(TEAM_OFF),
        share(None, None)
    );
}

#[test]
fn project_constructor_without_team_disables_link_sharing() {
    assert_eq!(
        SharePermissionV2::new_project_share_permission(None),
        share(None, None)
    );
}

#[test]
fn project_constructor_follows_team_default() {
    assert_eq!(
        SharePermissionV2::new_project_share_permission(TEAM_PUBLIC),
        share(Some(LinkShare::Public), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_project_share_permission(TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_project_share_permission(TEAM_OFF),
        share(None, None)
    );
}

#[test]
fn initiative_constructor_without_team_disables_link_sharing() {
    assert_eq!(
        SharePermissionV2::new_initiative_share_permission(None),
        share(None, None)
    );
}

#[test]
fn initiative_constructor_follows_team_default() {
    assert_eq!(
        SharePermissionV2::new_initiative_share_permission(TEAM_PUBLIC),
        share(Some(LinkShare::Public), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_initiative_share_permission(TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::View))
    );
    assert_eq!(
        SharePermissionV2::new_initiative_share_permission(TEAM_OFF),
        share(None, None)
    );
}

#[test]
fn resolved_permissions_never_have_a_level_without_a_scope() {
    // Mirrors the DB check constraint: linkShareAccessLevel must be NULL when linkShare is NULL.
    for team_default in [None, TEAM_PUBLIC, TEAM_TEAM, TEAM_OFF] {
        for permission in [
            SharePermissionV2::new_document_share_permission(Some(FileType::Md), team_default),
            SharePermissionV2::new_document_share_permission(Some(FileType::Pdf), team_default),
            SharePermissionV2::new_document_share_permission(None, team_default),
            SharePermissionV2::new_chat_share_permission(team_default),
            SharePermissionV2::new_project_share_permission(team_default),
            SharePermissionV2::new_initiative_share_permission(team_default),
        ] {
            assert_eq!(permission.team_share_access_level, None);
            if permission.link_share.is_none() {
                assert_eq!(permission.link_share_access_level, None);
            } else {
                assert!(permission.link_share_access_level.is_some());
            }
        }
    }
}

#[test]
fn link_share_state_round_trips_through_a_permission() {
    for state in [
        LinkShareState::Off,
        LinkShareState::On {
            scope: LinkShare::Public,
            level: AccessLevel::View,
        },
        LinkShareState::On {
            scope: LinkShare::Team,
            level: AccessLevel::Edit,
        },
    ] {
        let permission = SharePermissionV2::from_link_share_state(state);
        assert_eq!(permission.link_share_state(), state);
        assert_eq!(permission.team_share_access_level, None);
        assert_eq!(
            permission.link_share.is_some(),
            state != LinkShareState::Off
        );
    }
}

#[test]
fn from_link_share_state_ignores_entity_and_team_defaults() {
    assert_eq!(
        SharePermissionV2::from_link_share_state(LinkShareState::Off),
        share(None, None)
    );
    assert_eq!(
        SharePermissionV2::new_initiative_share_permission(TEAM_TEAM).link_share_state(),
        LinkShareState::On {
            scope: LinkShare::Team,
            level: AccessLevel::View,
        }
    );
}

#[test]
fn link_share_state_treats_a_scope_without_a_level_as_view() {
    assert_eq!(
        share(Some(LinkShare::Public), None).link_share_state(),
        LinkShareState::On {
            scope: LinkShare::Public,
            level: AccessLevel::View,
        }
    );
    assert_eq!(
        share(None, Some(AccessLevel::Edit)).link_share_state(),
        LinkShareState::Off
    );
}

#[test]
fn update_request_round_trip_preserves_omitted_fields() {
    let request = UpdateSharePermissionRequestV2 {
        link_share: None,
        link_share_access_level: None,
        team_share_access_level: None,
        channel_share_permissions: None,
    };

    let serialized = serde_json::to_value(&request).unwrap();
    assert!(serialized.get("linkShare").is_none());
    assert!(serialized.get("linkShareAccessLevel").is_none());
    assert!(serialized.get("teamShareAccessLevel").is_none());

    let deserialized: UpdateSharePermissionRequestV2 = serde_json::from_value(serialized).unwrap();
    assert_eq!(deserialized.link_share, None);
    assert_eq!(deserialized.link_share_access_level, None);
    assert_eq!(deserialized.team_share_access_level, None);
}

#[test]
fn team_share_update_round_trip_preserves_null_and_levels() {
    for (value, level) in [
        (json!(null), None),
        (json!("view"), Some(AccessLevel::View)),
        (json!("comment"), Some(AccessLevel::Comment)),
        (json!("edit"), Some(AccessLevel::Edit)),
    ] {
        let request: UpdateSharePermissionRequestV2 = serde_json::from_value(json!({
            "teamShareAccessLevel": value,
        }))
        .unwrap();
        assert_eq!(request.team_share_access_level, Some(level));
        assert_eq!(
            serde_json::to_value(&request).unwrap()["teamShareAccessLevel"],
            value
        );
        assert_eq!(request.link_share, None);
        assert_eq!(request.link_share_access_level, None);
    }
}

#[test]
fn team_share_read_serializes_null_and_levels_without_internal_state() {
    for level in [
        None,
        Some(AccessLevel::View),
        Some(AccessLevel::Comment),
        Some(AccessLevel::Edit),
    ] {
        let mut permission = share(None, None);
        permission.team_share_access_level = level;
        let serialized = serde_json::to_value(&permission).unwrap();
        assert_eq!(serialized.get("teamShareAccessLevel"), Some(&json!(level)));
        assert!(serialized.get("teamShareTeamId").is_none());
        assert!(serialized.get("teamShareRevision").is_none());
        assert_eq!(
            serde_json::from_value::<SharePermissionV2>(serialized).unwrap(),
            permission
        );
    }
}

#[test]
fn permission_schemas_expose_only_the_public_team_level() {
    use utoipa::PartialSchema;

    for schema in [
        SharePermissionV2::schema(),
        UpdateSharePermissionRequestV2::schema(),
    ] {
        let schema = serde_json::to_value(schema).unwrap();
        let properties = schema["properties"].as_object().unwrap();
        assert!(properties.contains_key("teamShareAccessLevel"));
        assert!(!properties.contains_key("teamShareTeamId"));
        assert!(!properties.contains_key("teamShareRevision"));
    }
}

#[test]
fn update_request_distinguishes_omitted_null_and_present_values() {
    let omitted: UpdateSharePermissionRequestV2 = serde_json::from_value(json!({})).unwrap();
    assert_eq!(omitted.link_share, None);
    assert_eq!(omitted.link_share_access_level, None);
    assert_eq!(omitted.team_share_access_level, None);

    let cleared: UpdateSharePermissionRequestV2 = serde_json::from_value(json!({
        "linkShare": null,
        "linkShareAccessLevel": null
    }))
    .unwrap();
    assert_eq!(cleared.link_share, Some(None));
    assert_eq!(cleared.link_share_access_level, Some(None));

    let updated: UpdateSharePermissionRequestV2 = serde_json::from_value(json!({
        "linkShare": "TEAM",
        "linkShareAccessLevel": "comment"
    }))
    .unwrap();
    assert_eq!(updated.link_share, Some(Some(LinkShare::Team)));
    assert_eq!(
        updated.link_share_access_level,
        Some(Some(AccessLevel::Comment))
    );
}

#[tokio::test]
async fn a_session_that_may_not_share_creates_private_items() {
    use agent_attribution::context::{Attribution, scope_attribution};
    use agent_attribution::scope::SessionScope;

    for scope in [SessionScope::Generation, SessionScope::NoSend] {
        let attribution = Attribution {
            scope: Some(scope),
            ..Attribution::default()
        };
        let permissions = scope_attribution(attribution, async {
            vec![
                SharePermissionV2::new_document_share_permission(Some(FileType::Md), None),
                SharePermissionV2::new_chat_share_permission(TEAM_PUBLIC),
                SharePermissionV2::new_project_share_permission(TEAM_TEAM),
                SharePermissionV2::new_initiative_share_permission(TEAM_PUBLIC),
                SharePermissionV2::from_link_share_state(LinkShareState::On {
                    scope: LinkShare::Public,
                    level: AccessLevel::Edit,
                }),
            ]
        })
        .await;
        for permission in permissions {
            assert_eq!(permission, share(None, None));
        }
    }
    assert_eq!(
        SharePermissionV2::new_chat_share_permission(TEAM_TEAM),
        share(Some(LinkShare::Team), Some(AccessLevel::View))
    );
}

#[test]
fn only_a_public_link_or_an_unscoped_level_change_opens_a_public_link() {
    let update = |json: &str| -> UpdateSharePermissionRequestV2 {
        serde_json::from_str(json).expect("valid update")
    };
    assert!(update(r#"{"linkShare":"PUBLIC"}"#).opens_public_link());
    assert!(update(r#"{"linkShare":"PUBLIC","linkShareAccessLevel":"edit"}"#).opens_public_link());
    // The link may already be public: a new level without the scope widens it.
    assert!(update(r#"{"linkShareAccessLevel":"edit"}"#).opens_public_link());
    for json in [
        r#"{}"#,
        r#"{"linkShare":null}"#,
        r#"{"linkShare":"TEAM"}"#,
        r#"{"linkShare":"TEAM","linkShareAccessLevel":"edit"}"#,
        r#"{"linkShareAccessLevel":null}"#,
        r#"{"teamShareAccessLevel":"view"}"#,
    ] {
        assert!(!update(json).opens_public_link(), "{json}");
    }
}
