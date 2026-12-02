use super::*;

#[test]
fn relative_dates_are_additive_and_bounded() {
    let mut configuration: ProjectTemplateConfiguration =
        serde_json::from_value(serde_json::json!({
            "propertyIds": [],
            "descriptionMarkdown": "",
            "dates": {
                "start": { "type": "relative", "days": 0 },
                "due": { "type": "relative", "days": 14 }
            }
        }))
        .expect("relative template configuration");
    assert!(configuration.validate().is_ok());
    assert!(configuration.dates.is_some());
    let mut oversized: ProjectTemplateConfiguration = serde_json::from_value(serde_json::json!({
        "propertyIds": [],
        "descriptionMarkdown": "",
        "dates": { "start": null, "due": { "type": "relative", "days": 1000000 } }
    }))
    .expect("date bounds are domain validation");
    assert!(oversized.validate().is_err());
}

#[test]
fn legacy_absolute_dates_remain_unchanged() {
    let mut configuration: ProjectTemplateConfiguration =
        serde_json::from_value(serde_json::json!({
            "propertyIds": ["00000000-0000-0000-0000-000000000001"],
            "defaults": [{
                "propertyId": "00000000-0000-0000-0000-000000000001",
                "value": { "type": "date", "value": "2026-12-08T00:00:00Z" }
            }],
            "descriptionMarkdown": ""
        }))
        .expect("legacy date configuration");
    assert!(configuration.validate().is_ok());
    assert!(configuration.dates.is_none());
    let encoded = serde_json::to_value(configuration).expect("configuration encoding");
    assert_eq!(
        encoded["defaults"][0]["value"]["value"],
        "2026-12-08T00:00:00Z"
    );
    assert!(encoded.get("dates").is_none());
}

#[test]
fn ownership_policy_never_grants_access_to_former_team_members() {
    use task_templates::policy::{Ownership, TeamAccess};

    let team = Uuid::new_v4();
    let owner = Ownership {
        user_id: None,
        team_id: Some(team),
        creator_id: Some("creator"),
    };
    assert!(!owner.visible_to("creator", None));
    assert!(!owner.can_manage("creator", None));
    assert!(owner.visible_to("member", Some(TeamAccess::Member)));
    assert!(!owner.can_manage("member", Some(TeamAccess::Member)));
    assert!(owner.can_manage("admin", Some(TeamAccess::Admin)));
    assert!(owner.can_manage("creator", Some(TeamAccess::Member)));
}

#[test]
fn personal_owner_cannot_be_overridden_by_a_team_role() {
    use task_templates::policy::{Ownership, TeamAccess};

    let owner = Ownership {
        user_id: Some("owner"),
        team_id: None,
        creator_id: Some("creator"),
    };
    assert!(owner.visible_to("owner", None));
    assert!(owner.can_manage("owner", None));
    assert!(!owner.visible_to("creator", Some(TeamAccess::Admin)));
    assert!(!owner.can_manage("creator", Some(TeamAccess::Admin)));
}
