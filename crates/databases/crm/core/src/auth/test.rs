use super::*;
use crate::record_visibility::{
    PrivateRecordEligibility, PrivateRecordsGate, RecordVisibilityError, RecordVisibilityFacts,
    RecordVisibilityRepository, RecordVisibilityService,
};
use entity_access_core::models::{EntityAccessReceipt, EntityType, TeamRole, ViewAccessLevel};

#[test]
fn private_record_requires_ownership_evidence_and_no_other_contributor() {
    let mut facts = RecordVisibilityFacts {
        private: false,
        is_owner: false,
        is_creator: false,
        own_mail: false,
        other_mail: false,
        inherited_private: false,
        other_private_child: false,
    };
    assert_eq!(
        facts.eligibility(),
        PrivateRecordEligibility::NoOwnershipEvidence
    );
    facts.is_creator = true;
    assert_eq!(facts.eligibility(), PrivateRecordEligibility::Eligible);
    facts.other_mail = true;
    assert_eq!(
        facts.eligibility(),
        PrivateRecordEligibility::SharedWithOthers
    );
    facts.is_creator = false;
    facts.own_mail = true;
    assert_eq!(
        facts.eligibility(),
        PrivateRecordEligibility::SharedWithOthers
    );
    facts.other_mail = false;
    assert_eq!(facts.eligibility(), PrivateRecordEligibility::Eligible);
    facts.other_private_child = true;
    assert_eq!(
        facts.eligibility(),
        PrivateRecordEligibility::SharedWithOthers
    );
    facts.other_private_child = false;
    facts.inherited_private = true;
    assert_eq!(facts.eligibility(), PrivateRecordEligibility::Inherited);
}

struct NoVisibilityStorage;
impl RecordVisibilityRepository for NoVisibilityStorage {
    async fn company_visibility(
        &self,
        _: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        panic!("staged authoring must not reach storage")
    }
    async fn contact_visibility(
        &self,
        _: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        panic!("staged authoring must not reach storage")
    }
}

impl PrivateRecordsGate for bool {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> bool {
        *self
    }
}

#[tokio::test]
async fn private_record_authoring_stays_closed_even_when_remote_flag_is_enabled()
-> anyhow::Result<()> {
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?;
    for enabled in [false, true] {
        let service = RecordVisibilityService::new(NoVisibilityStorage, enabled);
        assert!(matches!(
            service
                .authorize_change(&EntityAccessAuth::Authenticated(user.clone()))
                .await,
            Err(RecordVisibilityError::Unavailable)
        ));
        assert!(matches!(
            service.authorize_change(&EntityAccessAuth::Internal).await,
            Err(RecordVisibilityError::Record(CrmError::AccessDenied))
        ));
    }
    Ok(())
}

fn company_uuid() -> Uuid {
    Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111)
}

fn team_uuid() -> Uuid {
    Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222)
}

#[test]
fn company_receipt_exposes_company_id_and_team() {
    let company = company_uuid();
    let team = team_uuid();
    let access = CrmCompanyReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::dangerously_assert_internal_user(
            &company.to_string(),
            EntityType::CrmCompany,
        ),
        team,
        TeamRole::Owner,
    );

    assert_eq!(access.company_id().unwrap(), company);
    assert_eq!(access.team_id(), team);
    // dangerously_assert_internal_user grants Owner, which is Edit+.
    assert!(access.include_hidden());
}

#[test]
fn company_receipt_rejects_wrong_entity_type() {
    let access = CrmCompanyReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::dangerously_assert_internal_user(
            &company_uuid().to_string(),
            EntityType::Team,
        ),
        team_uuid(),
        TeamRole::Owner,
    );

    assert!(matches!(
        access.company_id(),
        Err(CrmError::InvalidRequest(_))
    ));
}

#[test]
fn contact_receipt_exposes_contact_id() {
    let contact = company_uuid();
    let access = CrmContactReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::dangerously_assert_internal_user(
            &contact.to_string(),
            EntityType::CrmContact,
        ),
        team_uuid(),
        TeamRole::Owner,
    );

    assert_eq!(access.contact_id().unwrap(), contact);
}

#[test]
fn team_receipt_from_team_receipt_validates_type_and_id() {
    let team = team_uuid();
    let ok = CrmTeamReceipt::<ViewAccessLevel>::from_team_receipt(
        EntityAccessReceipt::dangerously_assert_internal_user(&team.to_string(), EntityType::Team),
    )
    .unwrap();
    assert_eq!(ok.team_id(), team);

    // Wrong entity type is rejected.
    assert!(
        CrmTeamReceipt::<ViewAccessLevel>::from_team_receipt(
            EntityAccessReceipt::dangerously_assert_internal_user(
                &team.to_string(),
                EntityType::CrmCompany,
            ),
        )
        .is_err()
    );

    // Malformed team id is rejected.
    assert!(matches!(
        CrmTeamReceipt::<ViewAccessLevel>::from_team_receipt(
            EntityAccessReceipt::dangerously_assert_internal_user("not-a-uuid", EntityType::Team),
        ),
        Err(CrmError::InvalidTeamId)
    ));
}

#[test]
fn team_receipt_hidden_gate_derives_from_team_role() {
    use entity_access_core::models::{Entity, EntityPermission, MemberTeamRole, TeamRole};
    use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

    let team = team_uuid();
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    let receipt_with_role = |role: TeamRole| {
        CrmTeamReceipt::from_team_receipt(
            EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
                user.clone(),
                Entity {
                    entity_id: team.to_string(),
                    entity_type: EntityType::Team,
                },
                EntityPermission::TeamRole { role },
            )
            .unwrap(),
        )
        .unwrap()
    };

    assert!(!receipt_with_role(TeamRole::Member).include_hidden());
    assert!(receipt_with_role(TeamRole::Admin).include_hidden());
    assert!(receipt_with_role(TeamRole::Owner).include_hidden());
}

#[tokio::test]
async fn acting_user_bots_follow_current_member_access_without_changing_team_bot_scope() {
    use entity_access_core::models::{
        BotId, BotReceiptScope, Entity, EntityPermission, MemberTeamRole,
    };
    use macro_user_id::user_id::MacroUserIdStr;
    use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

    struct Membership {
        state: AtomicU8,
        reads: AtomicUsize,
    }
    impl CrmMemberAccess for Membership {
        async fn member_has_crm_access(&self, team: Uuid, user: &str) -> Result<bool, CrmError> {
            assert_eq!(team, team_uuid());
            assert_eq!(user, "macro|user@example.com");
            self.reads.fetch_add(1, Ordering::Relaxed);
            match self.state.load(Ordering::Relaxed) {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(CrmError::StorageLayerError(anyhow::anyhow!("unavailable"))),
            }
        }
    }
    let membership = Membership {
        state: AtomicU8::new(0),
        reads: AtomicUsize::new(0),
    };
    let receipt = |scope| {
        CrmTeamReceipt::<MemberTeamRole>::from_team_receipt(
            EntityAccessReceipt::try_new_bot(
                BotId::new_from_uuid(Uuid::from_u128(123)).into_storage_id(),
                scope,
                Entity {
                    entity_id: team_uuid().to_string(),
                    entity_type: EntityType::Team,
                },
                EntityPermission::TeamRole {
                    role: TeamRole::Member,
                },
            )
            .unwrap(),
        )
        .unwrap()
    };
    let actor = receipt(BotReceiptScope::User {
        acting_user: MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap(),
    });
    for state in [1, 0, 1] {
        membership.state.store(state, Ordering::Relaxed);
        assert_eq!(actor.check_access(&membership).await.is_ok(), state == 1);
    }
    membership.state.store(2, Ordering::Relaxed);
    assert!(matches!(
        actor.check_access(&membership).await,
        Err(CrmError::StorageLayerError(_))
    ));
    assert!(
        receipt(BotReceiptScope::Team {
            team_id: team_uuid()
        })
        .check_access(&membership)
        .await
        .is_ok()
    );
    for scope in [
        BotReceiptScope::Team {
            team_id: Uuid::from_u128(124),
        },
        BotReceiptScope::Channel {
            channel_id: Uuid::from_u128(125),
        },
    ] {
        assert!(matches!(
            receipt(scope).check_access(&membership).await,
            Err(CrmError::AccessDenied)
        ));
    }
    assert_eq!(membership.reads.load(Ordering::Relaxed), 4);
}

#[test]
fn an_import_check_is_classified_by_its_membership_before_its_entity() {
    use entity_access_core::models::{ImportAccess, ImportMembership};
    let team = team_uuid();
    let member = |team_id, crm_allowed| {
        Some(ImportMembership {
            team_id,
            team_role: TeamRole::Member,
            crm_allowed,
        })
    };
    let found = |membership, access: Option<u8>| ImportAccess { membership, access };

    // A grant that outlived the team does not hide the team change.
    for membership in [None, member(company_uuid(), true)] {
        assert!(matches!(
            import_access(found(membership, Some(1)), team),
            Err(CrmError::ImportTeamChanged)
        ));
    }
    assert!(matches!(
        import_access(found(member(team, false), Some(1)), team),
        Err(CrmError::AccessDenied)
    ));
    // An authorized member gets the entity's own decision, a miss included.
    assert_eq!(
        import_access(found(member(team, true), Some(1)), team).unwrap(),
        Some(1)
    );
    assert_eq!(
        import_access(found(member(team, true), None), team).unwrap(),
        None
    );
}
