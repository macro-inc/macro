//! The control plane over a recording audit log and runtime area.

use std::sync::{Arc, Mutex};

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use super::*;

#[derive(Debug, thiserror::Error)]
#[error("the audit log is down")]
struct Down;

/// Records what it is given; fails every write while `down`.
#[derive(Default)]
struct Audit {
    records: Mutex<Vec<AuditRecord>>,
    down: bool,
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
}

/// Counts the commands it runs.
#[derive(Default)]
struct Runtime {
    ran: Mutex<u32>,
}

impl RuntimeArea for Arc<Runtime> {
    async fn run(&self, _command: RuntimeCommand) -> Result<RuntimeOutcome, AdminError> {
        *self.ran.lock().unwrap() += 1;
        Ok(RuntimeOutcome::Desired { desired: None })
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
