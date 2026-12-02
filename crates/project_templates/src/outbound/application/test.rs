use super::*;
use crate::application::{ApplyRequest, PreparedProject, PreparedTask};
use crate::domain::StarterAssignee;
use initiative::domain::models::CreateInitiativeRequest;
use task_templates::domain::TaskTemplateConfiguration;

#[tokio::test]
async fn concurrent_admission_preserves_the_winner_and_progress_cascades() {
    let pool =
        PgPool::connect(&macro_env_var::read_env("DATABASE_URL").expect("local test database URL"))
            .await
            .unwrap();
    let id = Uuid::now_v7();
    let user = format!("application-test-{id}");
    let email = format!("{id}@example.invalid");
    let macro_id = Uuid::now_v7();
    let username = format!("macro|{email}");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)",
        macro_id,
        username,
        email,
        format!("test-{id}")
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user,
        email,
        macro_id
    )
    .execute(&pool)
    .await
    .unwrap();

    let task_id = Uuid::now_v7();
    let proposal = Snapshot {
        user: user.clone(),
        request: ApplyRequest {
            creation_id: id,
            template_id: Uuid::now_v7(),
            revision: 1,
            project: CreateInitiativeRequest::default(),
            time_zone: "UTC".into(),
            cleared_property_ids: vec![],
        },
        project: PreparedProject {
            id: Uuid::now_v7(),
            input: CreateInitiativeRequest::default(),
            start: None,
            due: None,
        },
        tasks: vec![PreparedTask {
            id: task_id,
            project_id: Uuid::now_v7(),
            configuration: TaskTemplateConfiguration {
                title: Some("First".into()),
                share_with_team: None,
                dates: None,
                property_ids: vec![],
                defaults: vec![],
                description_markdown: String::new(),
            },
            assignee: StarterAssignee::Unassigned,
            start: None,
            due: None,
        }],
        project_created: false,
        completed_tasks: vec![],
    };
    let other_project = Uuid::now_v7();
    let mut competing = proposal.clone();
    competing.project.id = other_project;
    let first = PgProjectApplications::new(pool.clone());
    let second = PgProjectApplications::new(pool.clone());
    let (a, b) = tokio::join!(first.admit(proposal), second.admit(competing));
    let a = a.unwrap();
    let b = b.unwrap();
    assert_eq!(a.project.id, b.project.id);

    first.record_project(id).await.unwrap();
    first.record_project(id).await.unwrap();
    first
        .record_tasks(id, &[task_id, Uuid::now_v7(), task_id])
        .await
        .unwrap();
    first.record_tasks(id, &[task_id]).await.unwrap();
    assert!(matches!(
        first.record_tasks(id, &vec![task_id; 101]).await,
        Err(Error::TooManyTasks)
    ));
    let stored = first.find(id).await.unwrap().unwrap();
    assert!(stored.project_created);
    assert_eq!(stored.completed_tasks, vec![task_id]);
    assert_eq!(stored.tasks[0].id, task_id);
    let original: serde_json::Value = sqlx::query_scalar!(
        "SELECT snapshot FROM project_template_application WHERE creation_id = $1",
        id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(original["project_created"], false);
    assert_eq!(original["completed_tasks"], serde_json::json!([]));

    // A page is bounded and its last ID continues the same stable ordering.
    sqlx::query!(
        "INSERT INTO project_template (id, user_id, creator_id, name, configuration)
         SELECT md5($1 || n::text)::uuid, $1, $1, 'Template',
            '{\"propertyIds\":[],\"descriptionMarkdown\":\"\"}'::jsonb
         FROM generate_series(1, 101) AS n",
        user
    )
    .execute(&pool)
    .await
    .unwrap();
    let templates = crate::outbound::PgProjectTemplates(pool.clone());
    let page = crate::domain::Repository::list(&templates, &user, None, None)
        .await
        .unwrap();
    assert_eq!(page.len(), 100);
    let next =
        crate::domain::Repository::list(&templates, &user, None, Some(page.last().unwrap().id))
            .await
            .unwrap();
    assert_eq!(next.len(), 1);
    assert!(!page.iter().any(|item| item.id == next[0].id));
    assert!(
        crate::domain::Repository::list(&templates, &user, None, Some(Uuid::now_v7()))
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, user)
        .execute(&pool)
        .await
        .unwrap();
    assert!(first.find(id).await.unwrap().is_none());
    sqlx::query!("DELETE FROM macro_user WHERE id = $1", macro_id)
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn application_lease_serializes_the_same_identity() {
    let pool =
        PgPool::connect(&macro_env_var::read_env("DATABASE_URL").expect("local test database URL"))
            .await
            .expect("pool");
    let repository = PgProjectApplications::new(pool.clone());
    let id = Uuid::now_v7();
    let mut lease = repository.acquire(id).await.expect("lease");
    let idle_timeout = sqlx::query_scalar!(
        "SELECT current_setting('idle_in_transaction_session_timeout') AS \"timeout!\""
    )
    .fetch_one(lease.as_mut())
    .await
    .unwrap();
    assert_eq!(idle_timeout, "0");
    let available = sqlx::query_scalar!(
        "SELECT pg_try_advisory_xact_lock(hashtextextended($1::text, 0))",
        id.to_string()
    )
    .fetch_one(&pool)
    .await
    .expect("lock query");
    assert_eq!(available, Some(false));
    lease.rollback().await.expect("release lease");
    let available = sqlx::query_scalar!(
        "SELECT pg_try_advisory_xact_lock(hashtextextended($1::text, 0))",
        id.to_string()
    )
    .fetch_one(&pool)
    .await
    .expect("released lock query");
    assert_eq!(available, Some(true));
}

#[tokio::test]
async fn held_application_guard_does_not_exhaust_progress_connections() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_millis(500))
        .connect(&macro_env_var::read_env("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let repository = PgProjectApplications::new(pool);
    let id = Uuid::now_v7();
    let lease = repository.acquire(id).await.unwrap();
    assert!(repository.find(id).await.unwrap().is_none());
    lease.rollback().await.unwrap();
}
