//! The control plane over a recording audit log and runtime area.

use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};
use hosted_runtimes::domain::runtime_admin::{
    AbandonedBy, RuntimeAbandonment, RuntimeCommand, RuntimeOutcome,
};
use hosted_runtimes::domain::runtime_update::{AbandonReason, RuntimeUpdateOutcome};

use super::*;
use crate::domain::AuditedRequest;

#[derive(Debug, thiserror::Error)]
#[error("the audit log is down")]
struct Down;

/// Records what it is given; fails every write while `down`. Reads back
/// `done` as the first finished command on any target.
#[derive(Default)]
struct Audit {
    records: Mutex<Vec<AuditRecord>>,
    down: bool,
    done: Option<(&'static str, &'static str, AuditedRequest)>,
}

impl AdminAudit for Arc<Audit> {
    type Err = Down;

    async fn record(&self, record: AuditRecord) -> Result<(), Down> {
        if self.down {
            return Err(Down);
        }
        self.records.lock().unwrap().push(record);
        Ok(())
    }

    async fn first_done(
        &self,
        area: &'static str,
        command: &'static str,
        _target: &str,
    ) -> Result<Option<AuditedRequest>, Down> {
        Ok(self
            .done
            .as_ref()
            .filter(|(done_area, done_command, _)| (*done_area, *done_command) == (area, command))
            .map(|(_, _, request)| request.clone()))
    }
}

/// Counts the commands it runs; answers `answer`, or no desired runtime.
#[derive(Default)]
struct Runtime {
    ran: Mutex<u32>,
    answer: Option<RuntimeOutcome>,
}

impl RuntimeArea for Arc<Runtime> {
    async fn run(&self, _command: RuntimeCommand) -> Result<RuntimeOutcome, AdminError> {
        *self.ran.lock().unwrap() += 1;
        Ok(self
            .answer
            .clone()
            .unwrap_or(RuntimeOutcome::Desired { desired: None }))
    }
}

fn desired() -> AdminCommand {
    AdminCommand::Runtime(RuntimeCommand::Desired {})
}

#[tokio::test]
async fn a_command_is_recorded_before_it_runs_and_after_it_ends() {
    let audit = Arc::new(Audit::default());
    let runtime = Arc::new(Runtime::default());
    let control_plane = ControlPlane::new(Arc::clone(&audit), Arc::clone(&runtime));

    control_plane
        .run(Actor::GithubRun { run_id: 42 }, desired())
        .await
        .unwrap();

    let records = audit.records.lock().unwrap().clone();
    let [
        AuditRecord::Requested {
            command_id: requested,
            actor,
            area,
            command,
            target,
            reason,
            dry_run,
        },
        AuditRecord::Finished {
            command_id: finished,
            outcome,
        },
    ] = records.as_slice()
    else {
        panic!("not a requested and a finished record: {records:?}");
    };
    assert_eq!(requested, finished);
    assert_eq!(*reason, None);
    assert!(!dry_run);
    assert_eq!(*actor, Actor::GithubRun { run_id: 42 });
    assert_eq!(
        (*area, *command, target.as_deref()),
        ("runtime", "desired", None)
    );
    assert_eq!(*outcome, "ok");
    assert_eq!(*runtime.ran.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_command_that_cannot_be_audited_does_not_run() {
    let runtime = Arc::new(Runtime::default());
    let control_plane = ControlPlane::new(
        Arc::new(Audit {
            down: true,
            ..Audit::default()
        }),
        Arc::clone(&runtime),
    );

    let refused = control_plane.run(Actor::Operator, desired()).await;

    assert_eq!(refused, Err(AdminError::Internal));
    assert_eq!(*runtime.ran.lock().unwrap(), 0);
}

#[tokio::test]
async fn an_area_not_built_yet_is_recorded_as_not_yet() {
    let audit = Arc::new(Audit::default());
    let control_plane = ControlPlane::new(Arc::clone(&audit), Arc::new(Runtime::default()));

    let refused = control_plane
        .run(
            Actor::Operator,
            AdminCommand::Agents(crate::domain::areas::agents::AgentCommand::List {
                of: crate::domain::areas::agents::AgentsOf::Team {
                    team: uuid::Uuid::nil(),
                },
            }),
        )
        .await;

    assert!(matches!(refused, Err(AdminError::NotYet { .. })));
    assert!(matches!(
        audit.records.lock().unwrap().last(),
        Some(AuditRecord::Finished {
            outcome: "notYet",
            ..
        })
    ));
}

#[tokio::test]
async fn an_abandoned_updates_status_says_who_abandoned_it_and_why_from_the_audit_log() {
    let id = uuid::Uuid::from_u128(7);
    let at = Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap();
    let audit = Arc::new(Audit {
        done: Some((
            "runtime",
            "abandon",
            AuditedRequest {
                actor: Actor::Operator,
                reason: Some("recreate".to_owned()),
                at,
            },
        )),
        ..Audit::default()
    });
    let runtime = Arc::new(Runtime {
        answer: Some(RuntimeOutcome::Status {
            id,
            result: Some(RuntimeUpdateOutcome::Abandoned),
            refusal: None,
            abandonment: None,
        }),
        ..Runtime::default()
    });
    let control_plane = ControlPlane::new(audit, runtime);

    let outcome = control_plane
        .run(
            Actor::Operator,
            AdminCommand::Runtime(RuntimeCommand::Status { id }),
        )
        .await
        .unwrap();

    assert_eq!(
        outcome,
        AdminOutcome::Runtime(RuntimeOutcome::Status {
            id,
            result: Some(RuntimeUpdateOutcome::Abandoned),
            refusal: None,
            abandonment: Some(RuntimeAbandonment {
                by: AbandonedBy::Operator,
                reason: AbandonReason::Recreate,
                at,
            }),
        })
    );
}

#[tokio::test]
async fn an_abandon_is_audited_with_its_reason() {
    let audit = Arc::new(Audit::default());
    let control_plane = ControlPlane::new(Arc::clone(&audit), Arc::new(Runtime::default()));
    let id = uuid::Uuid::from_u128(7);

    control_plane
        .run(
            Actor::Operator,
            AdminCommand::Runtime(RuntimeCommand::Abandon {
                id,
                reason: AbandonReason::Other,
                confirm: id,
            }),
        )
        .await
        .unwrap();

    let records = audit.records.lock().unwrap().clone();
    let Some(AuditRecord::Requested {
        command,
        target,
        reason,
        ..
    }) = records.first()
    else {
        panic!("no requested record: {records:?}");
    };
    assert_eq!(
        (*command, target.as_deref(), *reason),
        ("abandon", Some(id.to_string().as_str()), Some("other"))
    );
}
