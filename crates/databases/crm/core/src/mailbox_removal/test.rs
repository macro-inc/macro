use std::sync::{Arc, Mutex};

use entity_access_core::models::{
    Entity, EntityAccessReceipt, EntityPermission, EntityType, MemberTeamRole, TeamRole,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

use super::service::{
    MailboxRemovalRepository, MailboxRemovalService, MailboxRemovals, RemovalNotices,
};
use super::*;
use crate::auth::{CrmMemberAccess, CrmTeamReceipt};

const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const OTHER: &str = "macro|other@example.com";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// More people than a page of a company's people, all left by one deletion.
fn detached_people() -> Vec<Uuid> {
    (100..351).map(id).collect()
}

/// The sharing history entry of an admin's stop.
const STOP: Uuid = Uuid::from_u128(13);

fn mailbox(owner: &str, sharing: bool) -> SharedMailbox {
    SharedMailbox {
        link_id: id(7),
        email: "member@example.com".into(),
        user_id: owner.into(),
        sharing,
        is_shared_inbox: false,
    }
}

fn records() -> QualifiedRecords {
    QualifiedRecords {
        companies: vec![id(1)],
        contacts: vec![id(2), id(3)],
        archived_companies: 0,
    }
}

#[test]
fn the_revision_changes_with_the_mailbox_and_every_record() {
    let base = records().revision(id(7));
    assert_eq!(base, records().revision(id(7)));
    assert_ne!(base, records().revision(id(8)));
    let mut more = records();
    more.contacts.push(id(4));
    assert_ne!(base, more.revision(id(7)));
    // A record moving between the lists changes it too.
    let moved = QualifiedRecords {
        companies: vec![],
        contacts: vec![id(1), id(2), id(3)],
        archived_companies: 0,
    };
    assert_ne!(base, moved.revision(id(7)));
    // So does a company that was archived since.
    let archived = QualifiedRecords {
        archived_companies: 1,
        ..records()
    };
    assert_ne!(base, archived.revision(id(7)));
}

#[test]
fn a_preview_counts_what_the_removal_takes() {
    let preview = RemovalPreview::new(mailbox(MEMBER, false), &records());
    assert_eq!((preview.companies, preview.contacts), (1, 2));
    assert_eq!(preview.revision, records().revision(id(7)));
}

#[test]
fn members_see_only_their_own_removals() {
    let member = RemovalScope {
        team_id: id(1),
        actor: MEMBER.into(),
        admin: false,
    };
    assert_eq!(member.removed_by_filter(), Some(MEMBER));
    let admin = RemovalScope {
        admin: true,
        ..member
    };
    assert_eq!(admin.removed_by_filter(), None);
}

#[derive(Default)]
struct Repo {
    mailbox: Option<SharedMailbox>,
    replay_owner: Option<String>,
    /// The removal fails after sharing stopped.
    fail_remove: bool,
    /// An admin's stop of the mailbox its owner's sharing has not changed
    /// since.
    standing_stop: Option<Uuid>,
    /// The removal says it started, then waits to be resumed.
    gate: Option<(tokio::sync::Notify, tokio::sync::Notify)>,
    /// The deletion's request key already deleted the records.
    deletion_replayed: bool,
    calls: Mutex<Vec<String>>,
}

impl CrmMemberAccess for Arc<Repo> {
    async fn member_has_crm_access(&self, _: Uuid, user: &str) -> Result<bool, CrmError> {
        Ok(user != OTHER)
    }
}

impl Repo {
    fn log(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl MailboxRemovalRepository for Arc<Repo> {
    async fn shared_mailboxes(&self, _: Uuid) -> Result<Vec<SharedMailbox>, RemovalError> {
        self.log("mailboxes");
        Ok(self.mailbox.clone().into_iter().collect())
    }

    async fn shared_mailbox(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<SharedMailbox>, RemovalError> {
        Ok(self.mailbox.clone())
    }

    async fn qualify(
        &self,
        _: Uuid,
        _: Uuid,
        archived_companies: bool,
    ) -> Result<QualifiedRecords, RemovalError> {
        self.log(if archived_companies {
            "qualify with archived"
        } else {
            "qualify"
        });
        Ok(records())
    }

    async fn stop_sharing(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        _: Uuid,
    ) -> Result<Option<Uuid>, RemovalError> {
        assert!(scope.admin);
        self.log(format!("stop {}", mailbox.user_id));
        Ok(Some(STOP))
    }

    async fn standing_admin_stop(
        &self,
        _: Uuid,
        mailbox: &SharedMailbox,
    ) -> Result<Option<Uuid>, RemovalError> {
        self.log(format!("standing stop {}", mailbox.user_id));
        Ok(self.standing_stop)
    }

    async fn remove(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        _: &RemovalCommand,
    ) -> Result<RemovalCommitted, RemovalError> {
        assert!(!mailbox.sharing, "the removal runs once sharing stopped");
        if let Some((started, resume)) = &self.gate {
            started.notify_one();
            resume.notified().await;
        }
        self.log(format!("remove as {}", scope.actor));
        if self.fail_remove {
            return Err(RemovalError::Crm(CrmError::AccessDenied));
        }
        Ok(RemovalCommitted {
            removal_id: Some(id(9)),
            companies: records().companies,
            contacts: records().contacts,
            purge_after: None,
            replayed: false,
        })
    }

    async fn replayed_removal(
        &self,
        scope: &RemovalScope,
        _: &RemovalCommand,
    ) -> Result<Option<RemovalCommitted>, RemovalError> {
        self.log(format!("replay as {}", scope.actor));
        let Some(owner) = &self.replay_owner else {
            return Ok(None);
        };
        if !scope.admin && !owner.eq_ignore_ascii_case(&scope.actor) {
            return Ok(None);
        }
        Ok(Some(RemovalCommitted {
            removal_id: Some(id(9)),
            companies: records().companies,
            contacts: records().contacts,
            purge_after: None,
            replayed: true,
        }))
    }

    async fn removals(&self, scope: &RemovalScope) -> Result<Vec<RecordRemoval>, RemovalError> {
        self.log(format!("removals {:?}", scope.removed_by_filter()));
        Ok(Vec::new())
    }

    async fn removal(
        &self,
        scope: &RemovalScope,
        _: Uuid,
    ) -> Result<Option<RecordRemovalDetail>, RemovalError> {
        self.log(format!("removal {:?}", scope.removed_by_filter()));
        Ok(None)
    }

    async fn restore(
        &self,
        scope: &RemovalScope,
        _: Uuid,
        _: Option<&[RemovedRecord]>,
    ) -> Result<RestoreOutcome, RemovalError> {
        self.log(format!("restore as {}", scope.actor));
        Ok(RestoreOutcome::default())
    }

    async fn deletion_set(
        &self,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> Result<deletion::DeletionSet, RemovalError> {
        self.log(format!(
            "deletion set of {} as {}",
            records.len(),
            scope.actor
        ));
        Ok(deletion_set())
    }

    async fn delete_records(
        &self,
        scope: &RemovalScope,
        _: &deletion::DeletionCommand,
    ) -> Result<deletion::DeletionCommitted, RemovalError> {
        self.log(format!("delete as {}", scope.actor));
        let set = deletion_set();
        Ok(deletion::DeletionCommitted {
            outcome: deletion::DeletionOutcome {
                removal_id: id(9),
                companies: set.companies,
                contacts: set.contacts,
                blocked_domains: Vec::new(),
                purge_after: chrono::DateTime::UNIX_EPOCH,
            },
            detached: if self.deletion_replayed {
                Vec::new()
            } else {
                detached_people()
            },
            company_people: if self.deletion_replayed {
                Vec::new()
            } else {
                vec![deletion::DeletedCompanyPeople {
                    company: id(1),
                    team: vec![id(2), id(3), id(4)],
                    own: vec![id(5)],
                }]
            },
            replayed: self.deletion_replayed,
        })
    }
}

fn deletion_set() -> deletion::DeletionSet {
    deletion::DeletionSet {
        companies: vec![id(1)],
        contacts: vec![id(2), id(3)],
        domains: vec!["acme.example".into()],
        synced_companies: 1,
        pipelines: 2,
        discussions: 0,
    }
}

#[derive(Default)]
struct Notices(
    Mutex<Vec<String>>,
    Mutex<Vec<TrashedCounts>>,
    Mutex<Vec<Uuid>>,
);

#[async_trait::async_trait]
impl RemovalNotices for Notices {
    async fn sharing_stopped(&self, _: Uuid, member: &str, key: Uuid, trashed: TrashedCounts) {
        self.0.lock().unwrap().push(member.to_owned());
        self.1.lock().unwrap().push(trashed);
        self.2.lock().unwrap().push(key);
    }
}

fn receipt(user: &str, role: TeamRole) -> CrmTeamReceipt<MemberTeamRole> {
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str(user).unwrap().into_owned(),
            Entity {
                entity_id: id(1).to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}

fn command() -> RemovalCommand {
    RemovalCommand {
        link_id: id(7),
        revision: records().revision(id(7)),
        request_key: id(11),
    }
}

fn service(mailbox: Option<SharedMailbox>) -> (Arc<Repo>, Arc<Notices>, impl MailboxRemovals) {
    let repo = Arc::new(Repo {
        mailbox,
        ..Repo::default()
    });
    let notices = Arc::new(Notices::default());
    let service = MailboxRemovalService::new(repo.clone()).with_notices(notices.clone());
    (repo, notices, service)
}

#[tokio::test]
async fn only_admins_list_shared_mailboxes() {
    let (repo, _, service) = service(Some(mailbox(MEMBER, true)));
    assert!(matches!(
        service
            .shared_mailboxes(&receipt(MEMBER, TeamRole::Member))
            .await,
        Err(RemovalError::PermissionRequired)
    ));
    assert_eq!(
        service
            .shared_mailboxes(&receipt(ADMIN, TeamRole::Admin))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(repo.calls(), ["mailboxes"]);
}

#[tokio::test]
async fn a_member_removes_only_from_their_own_mailbox_once_it_stopped_sharing() {
    let (repo, notices, service) = service(Some(mailbox(ADMIN, false)));
    assert!(matches!(
        service
            .preview(&receipt(MEMBER, TeamRole::Member), id(7))
            .await,
        Err(RemovalError::MailboxUnavailable)
    ));
    assert!(matches!(
        service
            .remove(&receipt(MEMBER, TeamRole::Member), &command())
            .await,
        Err(RemovalError::MailboxUnavailable)
    ));
    assert!(repo.calls().is_empty());

    let (repo, _, service) = service_for(mailbox(MEMBER, true), &notices);
    assert!(matches!(
        service
            .remove(&receipt(MEMBER, TeamRole::Member), &command())
            .await,
        Err(RemovalError::StillSharing)
    ));
    assert_eq!(repo.calls(), [format!("replay as {MEMBER}")]);

    let (repo, _, service) = service_for(mailbox(MEMBER, false), &notices);
    let preview = service
        .preview(&receipt(MEMBER, TeamRole::Member), id(7))
        .await
        .unwrap();
    assert_eq!((preview.companies, preview.contacts), (1, 2));
    let outcome = service
        .remove(&receipt(MEMBER, TeamRole::Member), &command())
        .await
        .unwrap();
    assert_eq!(outcome.removal_id, Some(id(9)));
    assert!(!outcome.stopped_sharing);
    assert_eq!(repo.calls(), ["qualify", &format!("remove as {MEMBER}")]);
    assert!(notices.0.lock().unwrap().is_empty());
}

fn service_for(
    mailbox: SharedMailbox,
    notices: &Arc<Notices>,
) -> (Arc<Repo>, Arc<Notices>, impl MailboxRemovals) {
    let repo = Arc::new(Repo {
        mailbox: Some(mailbox),
        ..Repo::default()
    });
    let service = MailboxRemovalService::new(repo.clone()).with_notices(notices.clone());
    (repo, notices.clone(), service)
}

#[tokio::test]
async fn a_retry_after_the_removal_took_every_record_is_answered_from_its_key() {
    let repo = Arc::new(Repo {
        replay_owner: Some(MEMBER.into()),
        ..Repo::default()
    });
    let service = MailboxRemovalService::new(repo.clone());
    let outcome = service
        .remove(&receipt(MEMBER, TeamRole::Member), &command())
        .await
        .unwrap();
    assert_eq!(outcome.removal_id, Some(id(9)));
    assert_eq!(
        (outcome.companies, outcome.contacts),
        (records().companies, records().contacts)
    );
    assert!(!outcome.stopped_sharing);
    let admin = service
        .remove(&receipt(ADMIN, TeamRole::Admin), &command())
        .await
        .unwrap();
    assert_eq!(admin.removal_id, Some(id(9)));

    let repo = Arc::new(Repo::default());
    let service = MailboxRemovalService::new(repo.clone());
    assert!(matches!(
        service
            .remove(&receipt(MEMBER, TeamRole::Member), &command())
            .await,
        Err(RemovalError::MailboxUnavailable)
    ));
    assert_eq!(repo.calls(), [format!("replay as {MEMBER}")]);
}

#[tokio::test]
async fn an_admin_stops_a_sharing_mailbox_first_and_tells_its_owner() {
    let (repo, notices, service) = service(Some(mailbox(MEMBER, true)));
    let outcome = service
        .remove(&receipt(ADMIN, TeamRole::Admin), &command())
        .await
        .unwrap();
    assert!(outcome.stopped_sharing);
    assert_eq!(
        repo.calls(),
        [
            format!("replay as {ADMIN}"),
            format!("stop {MEMBER}"),
            format!("remove as {ADMIN}")
        ]
    );
    assert_eq!(*notices.0.lock().unwrap(), [MEMBER]);
    assert_eq!(
        *notices.1.lock().unwrap(),
        [TrashedCounts {
            companies: 1,
            contacts: 2
        }]
    );
    assert_eq!(*notices.2.lock().unwrap(), [STOP]);
}

#[tokio::test]
async fn a_failed_removal_still_tells_the_owner_their_sharing_stopped() {
    let repo = Arc::new(Repo {
        mailbox: Some(mailbox(MEMBER, true)),
        fail_remove: true,
        ..Repo::default()
    });
    let notices = Arc::new(Notices::default());
    let service = MailboxRemovalService::new(repo.clone()).with_notices(notices.clone());
    assert!(
        service
            .remove(&receipt(ADMIN, TeamRole::Admin), &command())
            .await
            .is_err()
    );
    assert_eq!(*notices.0.lock().unwrap(), [MEMBER]);
    assert_eq!(*notices.1.lock().unwrap(), [TrashedCounts::default()]);
    // The counts that follow go under the stop's entry, not this request.
    assert_eq!(*notices.2.lock().unwrap(), [command().request_key]);
}

#[tokio::test]
async fn a_retry_after_an_admin_stop_tells_the_owner_what_went_to_the_trash() {
    for (standing_stop, told) in [(Some(STOP), vec![MEMBER]), (None, vec![])] {
        let repo = Arc::new(Repo {
            mailbox: Some(mailbox(MEMBER, false)),
            standing_stop,
            ..Repo::default()
        });
        let notices = Arc::new(Notices::default());
        let service = MailboxRemovalService::new(repo.clone()).with_notices(notices.clone());
        let outcome = service
            .remove(&receipt(ADMIN, TeamRole::Admin), &command())
            .await
            .unwrap();
        assert!(!outcome.stopped_sharing);
        assert_eq!(
            repo.calls(),
            [
                format!("remove as {ADMIN}"),
                format!("standing stop {MEMBER}")
            ]
        );
        assert_eq!(*notices.0.lock().unwrap(), told);
        if standing_stop.is_some() {
            assert_eq!(
                *notices.1.lock().unwrap(),
                [TrashedCounts {
                    companies: 1,
                    contacts: 2
                }]
            );
            // One notice per stop: a stop whose own removal went through, or
            // an earlier retry, already sent this one.
            assert_eq!(*notices.2.lock().unwrap(), [STOP]);
        }
    }
}

#[tokio::test]
async fn a_dropped_request_still_removes_and_tells_the_owner() {
    let repo = Arc::new(Repo {
        mailbox: Some(mailbox(MEMBER, true)),
        gate: Some(Default::default()),
        ..Repo::default()
    });
    let notices = Arc::new(Notices::default());
    let service = Arc::new(MailboxRemovalService::new(repo.clone()).with_notices(notices.clone()));
    let request = tokio::spawn({
        let service = service.clone();
        async move {
            service
                .remove(&receipt(ADMIN, TeamRole::Admin), &command())
                .await
        }
    });
    let (started, resume) = repo.gate.as_ref().unwrap();
    started.notified().await;
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    resume.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while notices.0.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the owner hears of the stop");
    assert_eq!(
        *notices.1.lock().unwrap(),
        [TrashedCounts {
            companies: 1,
            contacts: 2
        }]
    );
    assert_eq!(*notices.2.lock().unwrap(), [STOP]);
    assert_eq!(
        repo.calls(),
        [
            format!("replay as {ADMIN}"),
            format!("stop {MEMBER}"),
            format!("remove as {ADMIN}")
        ]
    );
}

#[tokio::test]
async fn a_retry_after_the_mailbox_shared_again_gets_its_removal_and_stops_nothing() {
    let notices = Arc::new(Notices::default());
    for (actor, role) in [(MEMBER, TeamRole::Member), (ADMIN, TeamRole::Admin)] {
        let repo = Arc::new(Repo {
            mailbox: Some(mailbox(MEMBER, true)),
            replay_owner: Some(MEMBER.into()),
            ..Repo::default()
        });
        let service = MailboxRemovalService::new(repo.clone()).with_notices(notices.clone());
        let outcome = service
            .remove(&receipt(actor, role), &command())
            .await
            .unwrap();
        assert_eq!(outcome.removal_id, Some(id(9)));
        assert!(!outcome.stopped_sharing);
        assert_eq!(repo.calls(), [format!("replay as {actor}")]);
    }
    assert!(notices.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_an_admin_or_owner_counts_archived_companies() {
    let (repo, _, service) = service(Some(mailbox(MEMBER, false)));
    service
        .preview(&receipt(MEMBER, TeamRole::Member), id(7))
        .await
        .unwrap();
    service
        .preview(&receipt(ADMIN, TeamRole::Owner), id(7))
        .await
        .unwrap();
    assert_eq!(repo.calls(), ["qualify", "qualify with archived"]);
}

#[tokio::test]
async fn a_member_without_crm_access_is_refused() {
    let (repo, _, service) = service(Some(mailbox(OTHER, false)));
    assert!(matches!(
        service
            .preview(&receipt(OTHER, TeamRole::Member), id(7))
            .await,
        Err(RemovalError::Crm(CrmError::AccessDenied))
    ));
    assert!(repo.calls().is_empty());
}

#[tokio::test]
async fn the_trash_shows_a_member_their_own_removals_and_an_admin_every_one() {
    let (repo, _, service) = service(None);
    service
        .removals(&receipt(MEMBER, TeamRole::Member))
        .await
        .unwrap();
    service
        .removals(&receipt(ADMIN, TeamRole::Owner))
        .await
        .unwrap();
    assert!(matches!(
        service
            .removal(&receipt(MEMBER, TeamRole::Member), id(9))
            .await,
        Err(RemovalError::RemovalUnavailable)
    ));
    assert_eq!(
        repo.calls(),
        [
            format!("removals Some({MEMBER:?})"),
            "removals None".to_owned(),
            format!("removal Some({MEMBER:?})"),
        ]
    );
}

#[tokio::test]
async fn a_restore_names_at_least_one_record_and_not_too_many() {
    let (repo, _, service) = service(None);
    let admin = receipt(ADMIN, TeamRole::Admin);
    assert!(matches!(
        service.restore(&admin, id(9), Some(&[])).await,
        Err(RemovalError::Invalid(_))
    ));
    let many: Vec<_> = (0..=MAX_RESTORE_RECORDS as u128)
        .map(|n| RemovedRecord::Contact { id: id(n) })
        .collect();
    assert!(matches!(
        service.restore(&admin, id(9), Some(&many)).await,
        Err(RemovalError::Invalid(_))
    ));
    service.restore(&admin, id(9), None).await.unwrap();
    assert_eq!(repo.calls(), [format!("restore as {ADMIN}")]);
}

#[test]
fn the_deletion_revision_changes_with_every_record_and_domain() {
    let base = deletion_set().revision();
    assert_eq!(base, deletion_set().revision());
    let mut more = deletion_set();
    more.contacts.push(id(4));
    assert_ne!(base, more.revision());
    let moved = deletion::DeletionSet {
        companies: vec![],
        contacts: vec![id(1), id(2), id(3)],
        ..deletion_set()
    };
    assert_ne!(base, moved.revision());
    let domain = deletion::DeletionSet {
        domains: vec!["acme.example".into(), "acme.test".into()],
        ..deletion_set()
    };
    assert_ne!(base, domain.revision());
    // Counts shown to people are not part of it.
    let counted = deletion::DeletionSet {
        pipelines: 5,
        synced_companies: 0,
        ..deletion_set()
    };
    assert_eq!(base, counted.revision());
    assert_ne!(base, records().revision(id(7)));
}

fn deletion_command(records: Vec<RemovedRecord>) -> deletion::DeletionCommand {
    deletion::DeletionCommand {
        records,
        revision: deletion_set().revision(),
        request_key: id(11),
        block_domains: false,
    }
}

#[tokio::test]
async fn a_deletion_names_between_one_and_five_hundred_records() {
    let (repo, _, service) = service(None);
    let admin = receipt(ADMIN, TeamRole::Admin);
    let too_many: Vec<RemovedRecord> = (0..=deletion::MAX_DELETE_RECORDS as u128)
        .map(|n| RemovedRecord::Contact { id: id(100 + n) })
        .collect();
    for records in [Vec::new(), too_many] {
        assert!(matches!(
            service.preview_deletion(&admin, &records).await,
            Err(RemovalError::Invalid(_))
        ));
        assert!(matches!(
            service.delete(&admin, &deletion_command(records)).await,
            Err(RemovalError::Invalid(_))
        ));
    }
    assert!(repo.calls().is_empty());
    let preview = service
        .preview_deletion(&admin, &[RemovedRecord::Company { id: id(1) }])
        .await
        .unwrap();
    assert_eq!(
        (preview.companies, preview.contacts, preview.pipelines),
        (1, 2, 2)
    );
    assert_eq!(preview.synced_companies, 1);
    assert_eq!(preview.domains, ["acme.example"]);
    assert_eq!(preview.revision, deletion_set().revision());
    assert_eq!(repo.calls(), [format!("deletion set of 1 as {ADMIN}")]);
}

struct Changes(Arc<Repo>);

fn users(users: &[MacroUserIdStr<'static>]) -> String {
    users
        .iter()
        .map(|user| user.as_ref())
        .collect::<Vec<_>>()
        .join(",")
}

impl std::fmt::Debug for Changes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Changes")
    }
}

#[async_trait::async_trait]
impl crate::record_changes::RecordChanges for Changes {
    fn record_changed(&self, record: crate::record_changes::ChangedRecord) {
        self.0.log(format!("changed {record:?}"));
    }

    fn records_changed(&self, records: Vec<crate::record_changes::ChangedRecord>) {
        self.0.log(format!("changed {} people", records.len()));
        for record in records {
            self.record_changed(record);
        }
    }

    async fn viewers(
        &self,
        records: &[crate::record_changes::ChangedRecord],
    ) -> Vec<crate::record_changes::RecordViewers> {
        self.0.log(format!("viewers {records:?}"));
        records
            .iter()
            .map(|&record| crate::record_changes::RecordViewers {
                record,
                users: vec![MacroUserIdStr::parse_from_str(MEMBER).unwrap().into_owned()],
            })
            .collect()
    }

    fn visibility_changed(
        &self,
        records: Vec<crate::record_changes::ChangedRecord>,
        viewers_before: Vec<crate::record_changes::RecordViewers>,
    ) {
        let viewers: Vec<String> = viewers_before
            .iter()
            .map(|viewers| format!("{:?} {}", viewers.record, users(&viewers.users)))
            .collect();
        self.0.log(format!("tell {records:?} seen by {viewers:?}"));
    }

    fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        viewers_before: Vec<MacroUserIdStr<'static>>,
    ) {
        self.0.log(format!(
            "tell company {company} and people {people:?} seen by {}",
            users(&viewers_before)
        ));
    }
}

#[tokio::test]
async fn a_deletion_tells_each_company_with_its_people_the_named_people_and_the_detached_once_it_commits()
 {
    use crate::record_changes::ChangedRecord;
    for replayed in [false, true] {
        let repo = Arc::new(Repo {
            deletion_replayed: replayed,
            ..Repo::default()
        });
        let service = MailboxRemovalService::new(repo.clone())
            .with_record_changes(Arc::new(Changes(repo.clone())));
        let command = deletion_command(vec![
            RemovedRecord::Contact { id: id(3) },
            RemovedRecord::Company { id: id(1) },
            RemovedRecord::Company { id: id(1) },
        ]);
        let outcome = service
            .delete(&receipt(ADMIN, TeamRole::Admin), &command)
            .await
            .unwrap();
        assert_eq!(outcome.removal_id, id(9));
        let named = vec![ChangedRecord::Company(id(1)), ChangedRecord::Contact(id(3))];
        let mut expected = vec![format!("viewers {named:?}"), format!("delete as {ADMIN}")];
        // A retry of a committed deletion tells no one again.
        if !replayed {
            // The company's viewers stand for its Team people's; the named
            // person keeps their own, and the admin's private person is
            // told to the admin alone.
            expected.push(format!(
                "tell company {} and people {:?} seen by {MEMBER}",
                id(1),
                [id(2), id(4)]
            ));
            expected.push(format!(
                "tell {:?} seen by {:?}",
                [ChangedRecord::Contact(id(3)), ChangedRecord::Contact(id(5))],
                [
                    format!("{:?} {MEMBER}", ChangedRecord::Contact(id(3))),
                    format!("{:?} {ADMIN}", ChangedRecord::Contact(id(5))),
                ]
            ));
            // Every person the deletion left, a teammate's private ones
            // included: their viewers' open views drop the company.
            let detached = detached_people();
            expected.push(format!("changed {} people", detached.len()));
            expected.extend(
                detached
                    .into_iter()
                    .map(|person| format!("changed {:?}", ChangedRecord::Contact(person))),
            );
        }
        assert_eq!(repo.calls(), expected);
    }
}
