use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::domain::{
    models::{
        ChangedFile, Driver, MAX_DETAIL_BYTES, MAX_LINKS, MAX_PAGE, NoteFacts, RefusedLink,
        RevertRequest, SelfChange, TestsOutcome, TestsRun, WorkLogError,
    },
    ports::{EntityVisibility, TeamMembership},
    service::WorkLogService,
};

const AGENT: &str = "macro|agent@example.com";
const OWNER: &str = "macro|owner@example.com";
const STRANGER: &str = "macro|stranger@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7e);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn doc(id: &str) -> EntityLink {
    EntityLink {
        entity_type: EntityType::Document,
        entity_id: id.to_string(),
    }
}

/// The agent sees everything but `secret`; the owner sees everything but
/// `private`.
struct Visibility;

impl EntityVisibility for Visibility {
    async fn can_view(
        &self,
        user: &MacroUserIdStr<'_>,
        link: &EntityLink,
    ) -> Result<bool, rootcause::Report> {
        Ok(match user.as_ref() {
            AGENT => link.entity_id != "secret",
            _ => link.entity_id != "private",
        })
    }
}

/// The agent and its owner share the team; the stranger is on none.
struct Team;

impl TeamMembership for Team {
    async fn shared_team(
        &self,
        agent: &MacroUserIdStr<'_>,
        reader: &MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, rootcause::Report> {
        Ok((agent.as_ref() == AGENT && reader.as_ref() != STRANGER).then_some(TEAM))
    }

    async fn is_teammate(&self, user: &MacroUserIdStr<'_>) -> Result<bool, rootcause::Report> {
        Ok(user.as_ref() == AGENT)
    }
}

fn service(pool: &PgPool) -> WorkLogService<PgWorkLog, Visibility, Team> {
    WorkLogService::new(PgWorkLog::new(pool.clone()), Visibility, Team)
}

fn note(id: u128, links: Vec<EntityLink>) -> NewWorkLog {
    NewWorkLog {
        id: Uuid::from_u128(id),
        agent: user(AGENT),
        team_id: TEAM,
        wake_id: Some(Uuid::from_u128(900)),
        task_id: Some("task".to_string()),
        event: WorkLogEvent::Note(NoteFacts::default()),
        summary: "  Drafted the brief and filed it.  ".to_string(),
        links,
        occurred_at: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn a_teammate_writes_notes_and_its_team_reads_what_they_can_see(pool: PgPool) {
    let service = service(&pool);
    let written = service
        .write_from_runtime(note(1, vec![doc("brief"), doc("private"), doc("brief")]))
        .await
        .unwrap();
    assert_eq!(written, WriteOutcome::Written);
    let replay = service
        .write_from_runtime(note(1, vec![doc("brief")]))
        .await
        .unwrap();
    assert_eq!(replay, WriteOutcome::Replayed);
    service
        .write_system(NewWorkLog {
            event: WorkLogEvent::TakeOver(Driver {
                driver_user_id: user(OWNER),
            }),
            summary: "A person took over the computer".to_string(),
            task_id: None,
            links: Vec::new(),
            ..note(2, Vec::new())
        })
        .await
        .unwrap();

    let page = service
        .read(&user(OWNER), &user(AGENT), None, 1)
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(
        page.entries[0].event,
        WorkLogEvent::TakeOver(Driver {
            driver_user_id: user(OWNER)
        })
    );
    let rest = service
        .read(&user(OWNER), &user(AGENT), page.next_cursor, 10)
        .await
        .unwrap();
    assert_eq!(rest.next_cursor, None);
    let first = &rest.entries[0];
    assert_eq!(first.summary, "Drafted the brief and filed it.");
    assert_eq!(
        first.links,
        vec![doc("brief")],
        "private is hidden, brief once"
    );
    assert_eq!(first.task_id.as_deref(), Some("task"));

    assert!(matches!(
        service.read(&user(STRANGER), &user(AGENT), None, 10).await,
        Err(WorkLogError::NotFound("teammate"))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn the_runtime_cannot_link_what_it_cannot_see_or_claim_a_take_over(pool: PgPool) {
    let service = service(&pool);
    assert!(matches!(
        service
            .write_from_runtime(note(1, vec![doc("secret")]))
            .await,
        Err(WorkLogError::NotVisible(RefusedLink::Entity(
            EntityType::Document
        )))
    ));
    // A task id the teammate cannot open, such as one of its own jobs' ids,
    // is named as the task, so the runtime and the trace say which.
    let refused = service
        .write_from_runtime(NewWorkLog {
            task_id: Some("secret".to_string()),
            ..note(6, vec![doc("brief")])
        })
        .await;
    assert!(matches!(
        refused,
        Err(WorkLogError::NotVisible(RefusedLink::Task))
    ));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the teammate cannot see the task (taskId) it named"
    );
    assert!(matches!(
        service
            .write_from_runtime(NewWorkLog {
                event: WorkLogEvent::TakeOver(Driver {
                    driver_user_id: user(OWNER),
                }),
                ..note(2, Vec::new())
            })
            .await,
        Err(WorkLogError::InvalidInput(_))
    ));
    let too_many = (0..=MAX_LINKS).map(|i| doc(&format!("d{i}"))).collect();
    assert!(matches!(
        service.write_from_runtime(note(3, too_many)).await,
        Err(WorkLogError::InvalidInput(_))
    ));
    assert!(matches!(
        service
            .write_from_runtime(NewWorkLog {
                summary: "   ".to_string(),
                ..note(4, Vec::new())
            })
            .await,
        Err(WorkLogError::InvalidInput(_))
    ));
    let long = NoteFacts(
        [("text".to_string(), "x".repeat(MAX_DETAIL_BYTES))]
            .into_iter()
            .collect(),
    );
    assert!(matches!(
        service
            .write_from_runtime(NewWorkLog {
                event: WorkLogEvent::Note(long),
                ..note(5, Vec::new())
            })
            .await,
        Err(WorkLogError::InvalidInput(_))
    ));
    let stored: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM teammate_work_log"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[test]
fn a_kinds_detail_must_be_that_kinds() {
    assert_eq!(
        WorkLogEvent::from_parts(WorkLogKind::Note, None).unwrap(),
        WorkLogEvent::Note(NoteFacts::default())
    );
    assert_eq!(
        WorkLogEvent::from_parts(
            WorkLogKind::Captcha,
            Some(serde_json::json!({ "challenge": "recaptchaV2", "outcome": "budgetExceeded" }))
        )
        .unwrap()
        .kind(),
        WorkLogKind::Captcha
    );
    // A challenge or outcome the runtime never sends is refused.
    assert!(
        WorkLogEvent::from_parts(
            WorkLogKind::Captcha,
            Some(serde_json::json!({ "challenge": "hcaptcha", "outcome": "solved" }))
        )
        .is_err()
    );
    assert!(
        WorkLogEvent::from_parts(
            WorkLogKind::Captcha,
            Some(serde_json::json!({ "challenge": "turnstile", "outcome": "maybe" }))
        )
        .is_err()
    );
    assert!(WorkLogEvent::from_parts(WorkLogKind::Captcha, None).is_err());
    assert!(
        WorkLogEvent::from_parts(
            WorkLogKind::SignIn,
            Some(serde_json::json!({ "item": "i", "secret": "x" }))
        )
        .is_err()
    );
    assert!(
        WorkLogEvent::from_parts(
            WorkLogKind::HandBack,
            Some(serde_json::json!({ "driverUserId": OWNER, "reason": "refused" }))
        )
        .is_err()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn a_stored_row_whose_detail_breaks_its_kind_is_an_error_not_hidden(pool: PgPool) {
    sqlx::query!(
        r#"
        INSERT INTO teammate_work_log (id, agent_user_id, team_id, kind, summary, detail)
        VALUES ($1, $2, $3, 'captcha', 'Met a check', '{"nope": 1}')
        "#,
        Uuid::from_u128(9),
        AGENT,
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        service(&pool)
            .read(&user(OWNER), &user(AGENT), None, 10)
            .await,
        Err(WorkLogError::Internal(_))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn a_link_may_name_every_entity_type(pool: PgPool) {
    let repo = PgWorkLog::new(pool.clone());
    let links: Vec<EntityLink> = <EntityType as strum::IntoEnumIterator>::iter()
        .map(|entity_type| EntityLink {
            entity_type,
            entity_id: "one".to_string(),
        })
        .collect();
    repo.insert(&note(1, links.clone())).await.unwrap();

    let page = repo.page(&user(AGENT), None, 10).await.unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].links.len(), links.len());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn a_stored_link_of_an_unknown_entity_type_is_left_out_not_the_page(pool: PgPool) {
    service(&pool)
        .write_from_runtime(note(1, vec![doc("brief")]))
        .await
        .unwrap();
    // As a newer build that knows more entity types would have stored it.
    sqlx::query(
        "ALTER TABLE teammate_work_log_entity DROP CONSTRAINT teammate_work_log_entity_entity_type_check",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO teammate_work_log_entity (log_id, entity_type, entity_id) VALUES ($1, 'not_an_entity_type', 'other')",
    )
    .bind(Uuid::from_u128(1))
    .execute(&pool)
    .await
    .unwrap();

    let page = service(&pool)
        .read(&user(OWNER), &user(AGENT), None, 10)
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].links, vec![doc("brief")]);
}

fn self_change(id: u128) -> NewWorkLog {
    NewWorkLog {
        event: WorkLogEvent::SelfChange(SelfChange {
            cause: "my owner asked for shorter replies".to_string(),
            files: vec![ChangedFile {
                path: "PRINCIPLES.md".to_string(),
                before: Some("a1".to_string()),
                after: Some("b2".to_string()),
            }],
        }),
        summary: "Changed PRINCIPLES.md: shorter replies in channels".to_string(),
        task_id: None,
        ..note(id, Vec::new())
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn the_team_asks_once_to_revert_a_self_change_and_the_teammate_reads_the_request(
    pool: PgPool,
) {
    let service = service(&pool);
    let change = service.write_from_runtime(self_change(7)).await.unwrap();
    assert_eq!(change, WriteOutcome::Written);
    let asked = service
        .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(7))
        .await
        .unwrap();
    assert_eq!(asked, WriteOutcome::Written);
    let again = service
        .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(7))
        .await
        .unwrap();
    assert_eq!(again, WriteOutcome::Replayed);
    let requests = service.revert_requests(&user(AGENT), None).await.unwrap();
    assert_eq!(requests.next_cursor, None);
    assert_eq!(requests.entries.len(), 1);
    assert_eq!(
        requests.entries[0].event,
        WorkLogEvent::RevertRequested(RevertRequest {
            self_change: Uuid::from_u128(7),
            by: user(OWNER),
        })
    );
    // The Activity tab reads the change back as it was written.
    let page = service
        .read(&user(OWNER), &user(AGENT), None, 10)
        .await
        .unwrap();
    assert!(
        page.entries
            .iter()
            .any(|entry| entry.event == self_change(7).event)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn only_people_on_the_team_ask_for_a_revert_of_a_self_change_and_never_the_teammate(
    pool: PgPool,
) {
    let service = service(&pool);
    service.write_from_runtime(self_change(7)).await.unwrap();
    service
        .write_from_runtime(note(6, Vec::new()))
        .await
        .unwrap();
    let stranger = service
        .request_revert(&user(STRANGER), &user(AGENT), Uuid::from_u128(7))
        .await;
    assert!(matches!(stranger, Err(WorkLogError::NotFound("teammate"))));
    let itself = service
        .request_revert(&user(AGENT), &user(AGENT), Uuid::from_u128(7))
        .await;
    assert!(matches!(itself, Err(WorkLogError::Forbidden(_))));
    let a_note = service
        .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(6))
        .await;
    assert!(matches!(a_note, Err(WorkLogError::NotFound("self change"))));
    let no_row = service
        .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(99))
        .await;
    assert!(matches!(no_row, Err(WorkLogError::NotFound("self change"))));
    assert!(
        service
            .revert_requests(&user(AGENT), None)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    assert_ne!(
        crate::domain::service::revert_request_id(&user(AGENT), Uuid::from_u128(7)),
        crate::domain::service::revert_request_id(&user(OWNER), Uuid::from_u128(7)),
    );
    let runtime = service
        .write_from_runtime(NewWorkLog {
            event: WorkLogEvent::RevertRequested(RevertRequest {
                self_change: Uuid::from_u128(7),
                by: user(OWNER),
            }),
            ..note(8, Vec::new())
        })
        .await;
    assert!(matches!(runtime, Err(WorkLogError::InvalidInput(_))));
    // The teammate can't hide a request by writing first under its id.
    service
        .write_from_runtime(note(
            crate::domain::service::revert_request_id(&user(AGENT), Uuid::from_u128(7)).as_u128(),
            Vec::new(),
        ))
        .await
        .unwrap();
    let squatted = service
        .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(7))
        .await;
    assert!(matches!(squatted, Err(WorkLogError::Conflict)));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn the_runtime_records_a_landings_tests(pool: PgPool) {
    let service = service(&pool);
    let run = WorkLogEvent::Tests(TestsRun {
        sha: "abc123".to_string(),
        outcome: TestsOutcome::Failed,
        pass: 12,
        fail: 1,
        skip: 0,
        failing: vec!["chat > replies in a thread".to_string()],
        reason: None,
    });
    let written = service
        .write_from_runtime(NewWorkLog {
            event: run.clone(),
            summary: "12 passed, 1 failed".to_string(),
            task_id: None,
            ..note(9, Vec::new())
        })
        .await
        .unwrap();
    assert_eq!(written, WriteOutcome::Written);
    let page = service
        .read(&user(OWNER), &user(AGENT), None, 10)
        .await
        .unwrap();
    assert_eq!(page.entries[0].event, run);
    // An outcome the land never sends is refused.
    assert!(
        WorkLogEvent::from_parts(
            WorkLogKind::Tests,
            Some(serde_json::json!({ "sha": "a", "outcome": "flaky", "pass": 0, "fail": 0, "skip": 0, "failing": [] }))
        )
        .is_err()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("work_log"))
)]
async fn the_teammate_pages_through_every_revert_request(pool: PgPool) {
    let service = service(&pool);
    let count = u128::from(MAX_PAGE) + 2;
    for change in 1000..1000 + count {
        service
            .write_from_runtime(self_change(change))
            .await
            .unwrap();
        service
            .request_revert(&user(OWNER), &user(AGENT), Uuid::from_u128(change))
            .await
            .unwrap();
    }
    let first = service.revert_requests(&user(AGENT), None).await.unwrap();
    assert_eq!(first.entries.len(), usize::from(MAX_PAGE));
    let rest = service
        .revert_requests(&user(AGENT), first.next_cursor)
        .await
        .unwrap();
    assert_eq!(rest.entries.len(), 2);
    assert_eq!(rest.next_cursor, None);
    assert!(
        first
            .entries
            .iter()
            .chain(&rest.entries)
            .all(|entry| entry.event.kind() == WorkLogKind::RevertRequested)
    );
}
