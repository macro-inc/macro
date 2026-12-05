use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::domain::Actor;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_command_leaves_a_requested_and_a_finished_row(pool: PgPool) {
    let audit = PgAdminAudit::new(pool.clone());
    let command_id = Uuid::now_v7();

    audit
        .record(AuditRecord::Requested {
            command_id,
            actor: Actor::GithubRun { run_id: 42 },
            area: "runtime",
            command: "setDesired",
            target: Some("3.0.148".to_owned()),
            reason: Some("roll the fixed release".to_owned()),
        })
        .await
        .unwrap();
    audit
        .record(AuditRecord::Finished {
            command_id,
            outcome: "conflict",
        })
        .await
        .unwrap();

    let rows: Vec<_> = sqlx::query!(
        "SELECT phase, actor, github_run_id, target, reason, outcome FROM teammates_admin_audit \
         WHERE command_id = $1 ORDER BY id",
        command_id,
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
        (
            row.phase,
            row.actor,
            row.github_run_id,
            row.target,
            row.reason,
            row.outcome,
        )
    })
    .collect();
    assert_eq!(
        rows,
        vec![
            (
                "requested".to_owned(),
                Some("githubRun".to_owned()),
                Some(42),
                Some("3.0.148".to_owned()),
                Some("roll the fixed release".to_owned()),
                None,
            ),
            (
                "finished".to_owned(),
                None,
                None,
                None,
                None,
                Some("conflict".to_owned())
            ),
        ]
    );
}
