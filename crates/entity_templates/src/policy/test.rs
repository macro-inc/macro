use super::*;

#[test]
fn revision_guards_preserve_overflow_and_delete_limits() {
    assert!(!valid_revision(0, true));
    assert!(!valid_revision(-1, false));
    assert!(valid_revision(1, true));
    assert!(valid_revision(i64::MAX - 1, true));
    assert!(!valid_revision(i64::MAX, true));
    assert!(valid_revision(i64::MAX, false));
}

#[test]
fn ownership_policy_never_grants_access_to_former_team_members() {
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
