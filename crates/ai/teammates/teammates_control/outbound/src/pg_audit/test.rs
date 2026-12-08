use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use teammates_control_core::Actor;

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
            reason: None,
            dry_run: false,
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
        "SELECT phase, actor, github_run_id, target, outcome FROM teammates_admin_audit \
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
                None,
            ),
            (
                "finished".to_owned(),
                None,
                None,
                None,
                Some("conflict".to_owned())
            ),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_destructive_command_keeps_its_reason_kind(pool: PgPool) {
    let audit = PgAdminAudit::new(pool.clone());
    let command_id = Uuid::now_v7();

    audit
        .record(AuditRecord::Requested {
            command_id,
            actor: Actor::Operator,
            area: "agents",
            command: "remove",
            target: Some("01930000-0000-7000-8000-0000000000c1".to_owned()),
            reason: Some("seatEnded"),
            dry_run: false,
        })
        .await
        .unwrap();

    let reason = sqlx::query_scalar!(
        "SELECT reason FROM teammates_admin_audit WHERE command_id = $1",
        command_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reason.as_deref(), Some("seatEnded"));
}

/// Every reason a command can give is one the audit table takes, so no
/// command is refused for want of an audit row.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_command_reason_is_in_the_closed_set(pool: PgPool) {
    use strum::IntoEnumIterator;
    use team_agents_core::agent_admin::{CreationReason, RemovalReason};

    let audit = PgAdminAudit::new(pool.clone());
    let reasons = RemovalReason::iter()
        .map(<&'static str>::from)
        .chain(CreationReason::iter().map(<&'static str>::from));
    for given in reasons {
        let command_id = Uuid::now_v7();
        audit
            .record(AuditRecord::Requested {
                command_id,
                actor: Actor::Operator,
                area: "agents",
                command: "create",
                target: None,
                reason: Some(given),
                dry_run: false,
            })
            .await
            .unwrap();

        let reason = sqlx::query_scalar!(
            "SELECT reason FROM teammates_admin_audit WHERE command_id = $1",
            command_id,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(reason.as_deref(), Some(given));
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reason_outside_the_closed_set_is_refused(pool: PgPool) {
    let refused = PgAdminAudit::new(pool)
        .record(AuditRecord::Requested {
            command_id: Uuid::now_v7(),
            actor: Actor::Operator,
            area: "agents",
            command: "remove",
            target: None,
            reason: Some("the owner, Ada, asked"),
            dry_run: false,
        })
        .await;

    assert!(refused.is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dry_run_is_marked_on_its_requested_row(pool: PgPool) {
    let audit = PgAdminAudit::new(pool.clone());
    let command_id = Uuid::now_v7();
    audit
        .record(AuditRecord::Requested {
            command_id,
            actor: Actor::Operator,
            area: "agents",
            command: "remove",
            target: None,
            reason: Some("other"),
            dry_run: true,
        })
        .await
        .unwrap();
    audit
        .record(AuditRecord::Finished {
            command_id,
            outcome: "ok",
        })
        .await
        .unwrap();

    let rows: Vec<(String, Option<bool>)> = sqlx::query!(
        "SELECT phase, dry_run FROM teammates_admin_audit WHERE command_id = $1 ORDER BY id",
        command_id,
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.phase, row.dry_run))
    .collect();
    assert_eq!(
        rows,
        [
            ("requested".to_owned(), Some(true)),
            ("finished".to_owned(), None)
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_command_that_finished_ok_is_read_back_with_who_and_why(pool: PgPool) {
    let audit = PgAdminAudit::new(pool.clone());
    let target = Uuid::from_u128(7).to_string();
    // Refused, then done by a run, then repeated by an operator.
    for (actor, reason, outcome) in [
        (Actor::Operator, "other", "refused"),
        (Actor::GithubRun { run_id: 42 }, "recreate", "ok"),
        (Actor::Operator, "other", "ok"),
    ] {
        let command_id = Uuid::now_v7();
        audit
            .record(AuditRecord::Requested {
                command_id,
                actor,
                area: "runtime",
                command: "abandon",
                target: Some(target.clone()),
                reason: Some(reason),
                dry_run: false,
            })
            .await
            .unwrap();
        audit
            .record(AuditRecord::Finished {
                command_id,
                outcome,
            })
            .await
            .unwrap();
    }

    let done = audit
        .first_done("runtime", "abandon", &target)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(done.actor, Actor::GithubRun { run_id: 42 });
    assert_eq!(done.reason.as_deref(), Some("recreate"));
    assert_eq!(
        audit
            .first_done("runtime", "abandon", &Uuid::from_u128(8).to_string())
            .await
            .unwrap(),
        None
    );
}
