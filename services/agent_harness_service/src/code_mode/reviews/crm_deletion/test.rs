use super::{CrmDeletionReviews, CrmDeletions};
use agent_code_mode_core::CodeModeError;
use agent_code_mode_core::reviews::{
    CrmDeletionAttempt, CrmDeletionDraft, CrmDeletionRecord, CrmDeletionRecords,
    CrmDeletionRequest, MAX_CRM_DELETION_RECORDS, ReviewDrafts, ReviewId, ReviewRecord,
    ReviewTitle,
};
use agent_session_core::model::AgentSessionId;
use crm_core::auth::CrmTeamReceipt;
use crm_core::mailbox_removal::RemovalKind;
use crm_core::mailbox_removal::deletion::{DELETION_FLAG, MAX_DELETE_RECORDS};
use crm_core::mailbox_removal::service::{MailboxRemovalService, MailboxRemovals};
use crm_outbound::companies_repo::CompaniesRepositoryImpl;
use entity_access_core::models::MemberTeamRole;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FlagSnapshot, FlagValue};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

const OLU: &str = "macro|olu@deletion.example";
const KIM: &str = "macro|kim@deletion.example";
const ACME: Uuid = Uuid::from_u128(0xc1000000_0000_0000_0000_000000000001);
const KIMS_COMPANY: Uuid = Uuid::from_u128(0xc1000000_0000_0000_0000_000000000002);
const ADA: Uuid = Uuid::from_u128(0xa1000000_0000_0000_0000_000000000001);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn company(id: Uuid) -> CrmDeletionRecord {
    CrmDeletionRecord::Company { id }
}

fn removals(pool: &PgPool) -> MailboxRemovalService<CompaniesRepositoryImpl> {
    MailboxRemovalService::new(CompaniesRepositoryImpl::new(pool.clone()))
}

fn access(pool: &PgPool) -> EntityAccessServiceImpl<PgAccessRepository> {
    EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()))
}

fn deletions(
    pool: &PgPool,
    rolled_out: bool,
) -> CrmDeletions<
    MailboxRemovalService<CompaniesRepositoryImpl>,
    EntityAccessServiceImpl<PgAccessRepository>,
    FakeFeatureFlags,
> {
    let mut flags = FakeFeatureFlags::default();
    for person in [OLU, KIM] {
        flags.set(
            user(person),
            Ok(FlagSnapshot::new([(
                DELETION_FLAG.to_string(),
                FlagValue::Boolean(rolled_out),
            )])),
        );
    }
    CrmDeletions {
        removals: removals(pool),
        access: access(pool),
        flags,
    }
}

/// A review `person` is asked to approve, and its draft before counting.
fn review(person: &str, records: Vec<CrmDeletionRecord>) -> (ReviewRecord, CrmDeletionDraft) {
    let request = CrmDeletionRequest {
        records: CrmDeletionRecords::try_new(records).unwrap(),
        block_domains: None,
    };
    let draft = CrmDeletionDraft::from(request.clone());
    let record = ReviewRecord {
        id: ReviewId(Uuid::now_v7()),
        session_id: AgentSessionId::new_from_uuid(Uuid::now_v7()),
        acting_user: user(person),
        execution_id: None,
        turn_id: None,
        presented_at: None,
        title: ReviewTitle::try_new("Delete".to_owned()).unwrap(),
        revision: 0,
        updated_at: 0,
        items: ReviewDrafts::CrmDeletion([request]).into(),
        decision: None,
    };
    (record, draft)
}

/// Whether `person` still finds `id` in CRM.
async fn visible_to(pool: &PgPool, person: &str, id: Uuid) -> bool {
    let team = CrmTeamReceipt::<MemberTeamRole>::for_user(&access(pool), user(person))
        .await
        .unwrap();
    removals(pool)
        .preview_deletion(
            &team,
            &[crm_core::mailbox_removal::RemovedRecord::Company { id }],
        )
        .await
        .is_ok()
}

/// The card shows only what its person can see: a teammate's private
/// company the agent named is refused without being named back, even beside
/// one they can see, and a teammate's private person at a team company is
/// left out of the counts.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/crm_deletion.sql")
)]
async fn the_counts_hold_only_what_the_person_can_see(pool: PgPool) {
    let deletions = deletions(&pool, true);
    let (record, draft) = review(OLU, vec![company(ACME)]);
    let counted = deletions.count(&record, &draft).await.unwrap();
    let preview = counted.preview.as_ref().unwrap();
    assert_eq!((preview.companies, preview.contacts), (1, 1));
    assert_eq!(preview.domains, ["acme.example"]);
    assert!(counted.request_key.is_some());

    for records in [
        vec![company(KIMS_COMPANY)],
        vec![company(ACME), company(KIMS_COMPANY)],
    ] {
        let (record, draft) = review(OLU, records);
        let Err(CodeModeError::Invalid(reason)) = deletions.count(&record, &draft).await else {
            panic!("a teammate's private company must be refused");
        };
        assert!(reason.contains("isn't one the user can see"), "{reason}");
        assert!(!reason.contains(&KIMS_COMPANY.to_string()), "{reason}");
        assert!(!reason.contains("kims.example"), "{reason}");
    }
}

/// An approved deletion runs as the person who approved it, so the Trash
/// lists them as having deleted it; approving again after a lost answer
/// finds that deletion instead of deleting twice.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/crm_deletion.sql")
)]
async fn an_approved_deletion_is_the_approving_persons(pool: PgPool) {
    let deletions = deletions(&pool, true);
    let (record, draft) = review(OLU, vec![company(ACME)]);
    let counted = deletions.count(&record, &draft).await.unwrap();
    let CrmDeletionAttempt::Deleted(deleted) = deletions
        .delete(&user(OLU), &record, &counted)
        .await
        .unwrap()
    else {
        panic!("the counted records must be deleted");
    };
    assert_eq!(deleted.companies, [ACME]);
    // Kim's private person at Acme stays hers.
    assert_eq!(deleted.contacts, [ADA]);
    assert_eq!(
        deleted.blocked_domains.is_empty(),
        !counted.blocks_domains()
    );
    assert!(!visible_to(&pool, OLU, ACME).await);

    let team = CrmTeamReceipt::<MemberTeamRole>::for_user(&access(&pool), user(OLU))
        .await
        .unwrap();
    let trash = removals(&pool).removals(&team).await.unwrap();
    let [removal] = trash.as_slice() else {
        panic!("one deletion in the Trash, got {}", trash.len());
    };
    assert_eq!(removal.id, deleted.removal_id);
    assert_eq!(removal.kind, RemovalKind::Deletion);
    assert_eq!(removal.removed_by, OLU);

    let CrmDeletionAttempt::Deleted(again) = deletions
        .delete(&user(OLU), &record, &counted)
        .await
        .unwrap()
    else {
        panic!("a retry finds the first deletion");
    };
    assert_eq!(again.removal_id, deleted.removal_id);
}

/// Records that changed since the count are counted again, with a new
/// request key, and nothing is deleted.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/crm_deletion.sql")
)]
async fn records_that_changed_since_the_count_are_counted_again(pool: PgPool) {
    let deletions = deletions(&pool, true);
    let (record, draft) = review(OLU, vec![company(ACME)]);
    let counted = deletions.count(&record, &draft).await.unwrap();

    let (person, person_draft) = review(OLU, vec![CrmDeletionRecord::Contact { id: ADA }]);
    let person_counted = deletions.count(&person, &person_draft).await.unwrap();
    deletions
        .delete(&user(OLU), &person, &person_counted)
        .await
        .unwrap();

    let CrmDeletionAttempt::Changed(recounted) = deletions
        .delete(&user(OLU), &record, &counted)
        .await
        .unwrap()
    else {
        panic!("a changed company must be counted again");
    };
    let preview = recounted.preview.as_ref().unwrap();
    assert_eq!((preview.companies, preview.contacts), (1, 0));
    assert_ne!(recounted.request_key, counted.request_key);
    assert!(visible_to(&pool, OLU, ACME).await);
}

/// Only the team's delete role counts or approves a deletion, and only while
/// deleting is rolled out to the person.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/crm_deletion.sql")
)]
async fn only_the_delete_role_and_the_rollout_delete(pool: PgPool) {
    let (record, draft) = review(KIM, vec![company(ACME)]);
    let Err(CodeModeError::Invalid(reason)) = deletions(&pool, true).count(&record, &draft).await
    else {
        panic!("a member can't delete by default");
    };
    assert!(
        reason.contains("their team lets only admins and owners delete"),
        "{reason}"
    );

    let (record, draft) = review(OLU, vec![company(ACME)]);
    let Err(CodeModeError::Invalid(reason)) = deletions(&pool, false).count(&record, &draft).await
    else {
        panic!("deleting is off for the person");
    };
    assert!(reason.contains("isn't turned on"), "{reason}");

    let counted = deletions(&pool, true).count(&record, &draft).await.unwrap();
    let Err(CodeModeError::NotApprovable(reason)) = deletions(&pool, false)
        .delete(&user(OLU), &record, &counted)
        .await
    else {
        panic!("an approval after the rollout stopped deletes nothing");
    };
    assert!(reason.contains("nothing was deleted"), "{reason}");
    assert!(visible_to(&pool, OLU, ACME).await);
}

#[test]
fn a_review_names_at_most_what_one_deletion_takes() {
    assert_eq!(MAX_CRM_DELETION_RECORDS, MAX_DELETE_RECORDS);
}
