use super::*;
use crate::record_visibility::{
    PrivateRecordEligibility, PrivateRecordsGate, RecordVisibility, RecordVisibilityFacts,
    RecordVisibilityRepository, RecordVisibilityService, VisibilitySet,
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

/// Storage answering with fixed facts and recording each change it is asked for.
struct VisibilityStorage {
    facts: Option<RecordVisibilityFacts>,
    writes: std::sync::Arc<std::sync::Mutex<Vec<(Uuid, String, RecordVisibility)>>>,
}
impl RecordVisibilityRepository for VisibilityStorage {
    async fn company_visibility(
        &self,
        _: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        Ok(self.facts)
    }
    async fn contact_visibility(
        &self,
        _: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        Ok(self.facts)
    }
    async fn set_company_visibility(
        &self,
        _: Uuid,
        company: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        self.writes
            .lock()
            .unwrap()
            .push((company, actor.to_string(), to));
        Ok(self.set())
    }
    async fn set_contact_visibility(
        &self,
        _: Uuid,
        contact: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        self.writes
            .lock()
            .unwrap()
            .push((contact, actor.to_string(), to));
        Ok(self.set())
    }
    async fn company_people_page(
        &self,
        _: Uuid,
        _: Uuid,
        _: Option<Uuid>,
        _: i64,
    ) -> Result<Vec<Uuid>, CrmError> {
        Ok(Vec::new())
    }
}
impl VisibilityStorage {
    fn set(&self) -> Option<VisibilitySet> {
        self.facts.map(|facts| VisibilitySet {
            facts,
            changed: true,
        })
    }
}

#[async_trait::async_trait]
impl PrivateRecordsGate for bool {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Ok(*self)
    }
}

/// A rollout that couldn't be read.
#[derive(Debug)]
struct Unread;

#[async_trait::async_trait]
impl PrivateRecordsGate for Unread {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Err(CrmError::PrivateRecordsAvailabilityUnknown)
    }
}

const FACTS: RecordVisibilityFacts = RecordVisibilityFacts {
    private: false,
    is_owner: false,
    is_creator: true,
    own_mail: false,
    other_mail: false,
    inherited_private: false,
    other_private_child: false,
};

#[test]
fn a_record_turns_private_when_eligible_and_team_again_by_its_owner() {
    use crate::record_visibility::VisibilityChange;
    let refused = |facts: RecordVisibilityFacts, to| match facts.change_to(to) {
        Err(CrmError::PrivateRecordRefused(why)) => Some(why),
        _ => None,
    };
    assert_eq!(
        FACTS.change_to(RecordVisibility::Private).unwrap(),
        Some(VisibilityChange::TeamToPrivate)
    );
    assert_eq!(FACTS.change_to(RecordVisibility::Team).unwrap(), None);
    for (facts, why) in [
        (
            RecordVisibilityFacts {
                other_mail: true,
                ..FACTS
            },
            PrivateRecordEligibility::SharedWithOthers,
        ),
        (
            RecordVisibilityFacts {
                other_private_child: true,
                ..FACTS
            },
            PrivateRecordEligibility::SharedWithOthers,
        ),
        (
            RecordVisibilityFacts {
                is_creator: false,
                ..FACTS
            },
            PrivateRecordEligibility::NoOwnershipEvidence,
        ),
    ] {
        assert_eq!(refused(facts, RecordVisibility::Private), Some(why));
    }
    let private = RecordVisibilityFacts {
        private: true,
        is_owner: true,
        is_creator: false,
        other_mail: true,
        ..FACTS
    };
    assert_eq!(private.change_to(RecordVisibility::Private).unwrap(), None);
    assert_eq!(
        private.change_to(RecordVisibility::Team).unwrap(),
        Some(VisibilityChange::PrivateToTeam)
    );
    let inherited = RecordVisibilityFacts {
        inherited_private: true,
        ..FACTS
    };
    for to in [RecordVisibility::Private, RecordVisibility::Team] {
        assert_eq!(
            refused(inherited, to),
            Some(PrivateRecordEligibility::Inherited)
        );
    }
}

#[test]
fn a_record_created_to_be_private_is_stored_private_unless_its_company_already_is() {
    assert!(FACTS.private_at_creation().unwrap());
    let inherited = RecordVisibilityFacts {
        inherited_private: true,
        ..FACTS
    };
    assert!(!inherited.private_at_creation().unwrap());
    let shared = RecordVisibilityFacts {
        other_mail: true,
        ..FACTS
    };
    assert!(matches!(
        shared.private_at_creation(),
        Err(CrmError::PrivateRecordRefused(
            PrivateRecordEligibility::SharedWithOthers
        ))
    ));
}

#[tokio::test]
async fn only_a_persons_own_session_with_private_records_on_changes_visibility()
-> anyhow::Result<()> {
    use entity_access_core::models::{BotId, BotReceiptScope, EditAccessLevel};
    use macro_user_id::cowlike::CowLike;
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?.into_owned();
    let company = company_uuid();
    let receipt = |auth: &str| {
        let receipt = match auth {
            "user" => {
                EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
                    user.clone(),
                    &company.to_string(),
                    EntityType::CrmCompany,
                )
            }
            "agent" => EntityAccessReceipt::dangerously_assert_bot(
                BotId::new_from_uuid(Uuid::from_u128(123)).into_storage_id(),
                BotReceiptScope::User {
                    acting_user: user.clone(),
                },
                &company.to_string(),
                EntityType::CrmCompany,
            ),
            _ => EntityAccessReceipt::dangerously_assert_internal_user(
                &company.to_string(),
                EntityType::CrmCompany,
            ),
        };
        CrmCompanyReceipt::new(receipt, team_uuid(), TeamRole::Member)
    };
    let writes = std::sync::Arc::default();
    let storage = || VisibilityStorage {
        facts: Some(FACTS),
        writes: std::sync::Arc::clone(&writes),
    };
    let read_before = std::sync::atomic::AtomicUsize::new(0);
    let before = || async {
        read_before.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    };
    let closed = RecordVisibilityService::new(storage(), false);
    assert!(matches!(
        closed
            .set_company(&receipt("user"), RecordVisibility::Private, before())
            .await,
        Err(CrmError::PrivateRecordsUnavailable)
    ));
    let open = RecordVisibilityService::new(storage(), true);
    for auth in ["agent", "internal"] {
        assert!(matches!(
            open.set_company(&receipt(auth), RecordVisibility::Private, before())
                .await,
            Err(CrmError::AccessDenied)
        ));
    }
    let by_program = agent_attribution::context::as_program(open.set_company(
        &receipt("user"),
        RecordVisibility::Private,
        before(),
    ))
    .await;
    assert!(
        matches!(by_program, Err(CrmError::PrivateRecordsUnavailable)),
        "{by_program:?}"
    );
    assert_eq!(
        read_before.load(std::sync::atomic::Ordering::Relaxed),
        0,
        "nothing is read for a refused caller"
    );
    let (_, told) = open
        .set_company(&receipt("user"), RecordVisibility::Private, before())
        .await?;
    assert_eq!(told, Some(()));
    assert_eq!(read_before.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(
        *writes.lock().unwrap(),
        [(
            company,
            user.as_ref().to_string(),
            RecordVisibility::Private
        )]
    );
    Ok(())
}

#[tokio::test]
async fn an_unread_rollout_asks_for_a_retry_instead_of_answering_off() -> anyhow::Result<()> {
    use entity_access_core::models::EditAccessLevel;
    use macro_user_id::cowlike::CowLike;
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?.into_owned();
    let company = company_uuid();
    let viewer = CrmCompanyReceipt::new(
        EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
            user.clone(),
            &company.to_string(),
            EntityType::CrmCompany,
        ),
        team_uuid(),
        TeamRole::Member,
    );
    let editor = CrmCompanyReceipt::new(
        EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
            user,
            &company.to_string(),
            EntityType::CrmCompany,
        ),
        team_uuid(),
        TeamRole::Member,
    );
    let writes = std::sync::Arc::default();
    let storage = || VisibilityStorage {
        facts: Some(FACTS),
        writes: std::sync::Arc::clone(&writes),
    };
    let unread = RecordVisibilityService::new(storage(), Unread);
    assert!(matches!(
        unread.company(&viewer).await,
        Err(CrmError::PrivateRecordsAvailabilityUnknown)
    ));
    let read_before = std::sync::atomic::AtomicUsize::new(0);
    let set = unread
        .set_company(&editor, RecordVisibility::Private, async {
            read_before.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        })
        .await;
    assert!(
        matches!(set, Err(CrmError::PrivateRecordsAvailabilityUnknown)),
        "{set:?}"
    );
    assert_eq!(read_before.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert!(writes.lock().unwrap().is_empty());
    let off = RecordVisibilityService::new(storage(), false);
    assert!(!off.company(&viewer).await?.authoring);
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
