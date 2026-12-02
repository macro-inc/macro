use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::domain::{
    models::{Driver, MAX_DETAIL_BYTES, MAX_LINKS, NoteFacts, WorkLogError},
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
        Err(WorkLogError::NotFound(_))
    ));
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
