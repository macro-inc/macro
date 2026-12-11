//! An import's entity checks (the deal's pipeline grant and tracked record,
//! a contact's explicit company) read the caller's membership with the
//! entity: a member who leaves the team, or loses CRM access in it, after
//! the import's team preflight is refused as that, not as an entity they
//! cannot see.
//!
//! Each window is reached with table locks, never sleeps: a test holds the
//! table the check reads next, waits until the import blocks on it, and
//! commits the membership change with the release, so the check reads it.

use super::*;
use crm_core::crm_transfer::TransferError;
use crm_core::import_requests::ImportRequest;
use crm_core::record_import::CrmRecordImports;
use std::future::Future;
use tokio::time::Instant;

#[derive(Clone, Copy, Debug)]
enum Change {
    /// The member leaves the team.
    Leave,
    /// The member stays, without CRM access.
    LoseCrm,
}

impl Change {
    async fn apply(self, conn: &mut sqlx::PgConnection, user: &str) {
        match self {
            Change::Leave => sqlx::query!("DELETE FROM team_user WHERE user_id = $1", user)
                .execute(&mut *conn)
                .await
                .unwrap(),
            Change::LoseCrm => sqlx::query!(
                "UPDATE team_user SET crm_access = false WHERE user_id = $1",
                user
            )
            .execute(&mut *conn)
            .await
            .unwrap(),
        };
    }

    fn assert_refused(self, team_changed: bool, access_denied: bool, error: &dyn std::fmt::Debug) {
        match self {
            Change::Leave => assert!(team_changed, "{error:?}"),
            Change::LoseCrm => assert!(access_denied, "{error:?}"),
        }
    }
}

fn workflow_refused(change: Change, error: &WorkflowError) {
    change.assert_refused(
        error.team_changed(),
        matches!(
            error,
            WorkflowError::Crm(CrmError::AccessDenied)
                | WorkflowError::Pipeline(PipelineError::Crm(CrmError::AccessDenied))
        ),
        error,
    );
}

/// Hold `table` exclusively in a transaction of its own.
async fn hold(pool: &PgPool, table: &str) -> (sqlx::Transaction<'static, sqlx::Postgres>, i32) {
    let mut held = pool.begin().await.unwrap();
    match table {
        "entity_access" => sqlx::query!("LOCK TABLE entity_access IN ACCESS EXCLUSIVE MODE"),
        "crm_companies" => sqlx::query!("LOCK TABLE crm_companies IN ACCESS EXCLUSIVE MODE"),
        "crm_import_requests" => {
            sqlx::query!("LOCK TABLE crm_import_requests IN ACCESS EXCLUSIVE MODE")
        }
        other => panic!("no lock for {other}"),
    }
    .execute(&mut *held)
    .await
    .unwrap();
    let pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    (held, pid)
}

/// Returns once another backend waits on a lock backend `holder` holds.
async fn waited_on(pool: &PgPool, holder: i32, deadline: Instant) {
    while Instant::now() < deadline {
        if sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
               ) AS "waiting!""#,
            holder
        )
        .fetch_one(pool)
        .await
        .unwrap()
        {
            return;
        }
    }
    panic!("the import never waited on backend {holder} before the deadline");
}

/// Run `import`, stopping it at each of `tables` in turn: the next table is
/// held before the current one is released, so the import runs on to the
/// next read of it. At the last, `change` commits in the holding transaction:
/// leaving the team runs a trigger that writes `crm_companies`, which another
/// transaction could not do under the hold.
async fn change_at<T>(
    pool: &PgPool,
    tables: &[&str],
    change: Change,
    user: &str,
    import: impl Future<Output = T>,
) -> T {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    let (mut held, mut holder) = hold(pool, tables[0]).await;
    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(import, async {
            for table in &tables[1..] {
                waited_on(pool, holder, deadline).await;
                let (next, pid) = hold(pool, table).await;
                std::mem::replace(&mut held, next).commit().await.unwrap();
                holder = pid;
            }
            waited_on(pool, holder, deadline).await;
            change.apply(&mut held, user).await;
            held.commit().await.unwrap();
        })
    })
    .await;
    let Ok((imported, ())) = joined else {
        panic!("the import never reached {tables:?} before the deadline");
    };
    imported
}

async fn request(access: &Access, user: &str) -> ImportRequest {
    ImportRequest {
        team_id: access
            .get_user_team(&viewer(user).user_id)
            .await
            .unwrap()
            .unwrap()
            .team_id,
        id: Uuid::now_v7(),
    }
}

/// A team deals pipeline its importer made (and so also holds directly).
async fn deals(fixture: &Fixture) -> Uuid {
    let owner = viewer(OWNER);
    let imported = fixture
        .workflows
        .import_pipeline(
            &owner,
            NewPipeline {
                name: "Imported deals".into(),
                record_type: Some(PipelineRecordType::Company),
                sharing: PipelineSharing::Team,
                stages: vec!["Open".into()],
                fields: Vec::new(),
            },
            request(&fixture.access, OWNER).await,
        )
        .await
        .unwrap();
    match imported {
        ImportedPipelineOverview::Live { overview, .. } => overview.pipeline.pipeline.id,
        ImportedPipelineOverview::Unavailable => panic!("the pipeline is unavailable"),
    }
}

fn deal(company: Uuid) -> EntryAddition {
    EntryAddition {
        record: Some(RecordTarget::Id(company)),
        set: Vec::new(),
    }
}

async fn made_receipts(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE made_at IS NOT NULL AND kind <> 'pipeline'"#
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The deal import, stopped at `tables`, with the membership changed there.
async fn deal_changed_at(pool: PgPool, tables: &[&str], change: Change) {
    let fixture = fixture(&pool).await;
    let pipeline = deals(&fixture).await;
    let request = request(&fixture.access, OWNER).await;
    let owner = viewer(OWNER);

    let imported = change_at(
        &pool,
        tables,
        change,
        OWNER,
        fixture
            .workflows
            .import_entry(&owner, pipeline, deal(fixture.acme), request),
    )
    .await;

    workflow_refused(change, &imported.unwrap_err());
    assert_eq!(made_receipts(&pool).await, 0);
}

// The fresh entry's pipeline grant.
const PIPELINE_GRANT: &[&str] = &["entity_access"];
// The fresh entry's tracked company.
const TRACKED_COMPANY: &[&str] = &["crm_companies"];
// The write's pipeline grant, after the reservation.
const WRITE_GRANT: &[&str] = &["entity_access", "crm_import_requests", "entity_access"];
// The write's tracked company, after the reservation.
const WRITE_COMPANY: &[&str] = &["entity_access", "crm_import_requests", "crm_companies"];

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_before_the_deal_pipeline_grant_is_a_team_change(pool: PgPool) {
    deal_changed_at(pool, PIPELINE_GRANT, Change::Leave).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_loses_crm_before_the_deal_pipeline_grant_is_denied(pool: PgPool) {
    deal_changed_at(pool, PIPELINE_GRANT, Change::LoseCrm).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_before_the_deal_company_check_is_a_team_change(pool: PgPool) {
    deal_changed_at(pool, TRACKED_COMPANY, Change::Leave).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_loses_crm_before_the_deal_company_check_is_denied(pool: PgPool) {
    deal_changed_at(pool, TRACKED_COMPANY, Change::LoseCrm).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_before_the_deal_writes_pipeline_grant_is_a_team_change(pool: PgPool) {
    deal_changed_at(pool, WRITE_GRANT, Change::Leave).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_loses_crm_before_the_deal_writes_pipeline_grant_is_denied(pool: PgPool) {
    deal_changed_at(pool, WRITE_GRANT, Change::LoseCrm).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_before_the_deal_writes_company_check_is_a_team_change(pool: PgPool) {
    deal_changed_at(pool, WRITE_COMPANY, Change::Leave).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_loses_crm_before_the_deal_writes_company_check_is_denied(pool: PgPool) {
    deal_changed_at(pool, WRITE_COMPANY, Change::LoseCrm).await;
}

fn imports(fixture: &Fixture) -> CrmRecordImports<Crm, Access, Workflows> {
    CrmRecordImports::new(
        fixture.crm.clone(),
        fixture.access.clone(),
        Arc::new(Workflows::new(
            fixture.pipelines.clone(),
            fixture.crm.clone(),
            fixture.access.clone(),
        )),
    )
}

/// A contact import under an explicit company, with the membership changed
/// before its company is checked.
async fn contact_changed_at_its_company(pool: PgPool, change: Change) {
    let fixture = fixture(&pool).await;
    let request = request(&fixture.access, OWNER).await;

    let imported = change_at(
        &pool,
        &["crm_companies"],
        change,
        OWNER,
        imports(&fixture).create_contact(
            &viewer(OWNER),
            "Pat Doe",
            &["pat@acme.example.com".to_owned()],
            Some(fixture.acme),
            request,
        ),
    )
    .await;

    let error = imported.unwrap_err();
    change.assert_refused(
        error.team_changed(),
        matches!(error, TransferError::Crm(CrmError::AccessDenied)),
        &error,
    );
    assert_eq!(made_receipts(&pool).await, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_before_a_contacts_company_check_is_a_team_change(pool: PgPool) {
    contact_changed_at_its_company(pool, Change::Leave).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_loses_crm_before_a_contacts_company_check_is_denied(pool: PgPool) {
    contact_changed_at_its_company(pool, Change::LoseCrm).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_cannot_see_the_entity_keeps_the_entity_refusal(pool: PgPool) {
    let fixture = fixture(&pool).await;
    let pipeline = deals(&fixture).await;
    let member = viewer(MEMBER);
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        fixture.acme
    )
    .execute(&pool)
    .await
    .unwrap();

    // A hidden company, for a deal and as a contact's company.
    let hidden_deal = fixture
        .workflows
        .import_entry(
            &member,
            pipeline,
            deal(fixture.acme),
            request(&fixture.access, MEMBER).await,
        )
        .await
        .unwrap_err();
    let hidden_parent = imports(&fixture)
        .create_contact(
            &member,
            "Pat Doe",
            &["pat@acme.example.com".to_owned()],
            Some(fixture.acme),
            request(&fixture.access, MEMBER).await,
        )
        .await
        .unwrap_err();
    // A pipeline the member holds no grant on, and one that is gone.
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND source_type = 'team'",
        pipeline
    )
    .execute(&pool)
    .await
    .unwrap();
    let private_pipeline = fixture
        .workflows
        .import_entry(
            &member,
            pipeline,
            deal(fixture.globex),
            request(&fixture.access, MEMBER).await,
        )
        .await
        .unwrap_err();
    let missing_pipeline = fixture
        .workflows
        .import_entry(
            &member,
            Uuid::now_v7(),
            deal(fixture.globex),
            request(&fixture.access, MEMBER).await,
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            hidden_deal,
            WorkflowError::Access(AccessError::Unauthorized)
        ),
        "{hidden_deal:?}"
    );
    assert!(
        matches!(&hidden_parent, TransferError::Invalid(message) if message == "Its company is not visible to the user."),
        "{hidden_parent:?}"
    );
    for refused in [&private_pipeline, &missing_pipeline] {
        assert!(
            matches!(refused, WorkflowError::Access(AccessError::Unauthorized)),
            "{refused:?}"
        );
    }
    assert_eq!(made_receipts(&pool).await, 0);
}
