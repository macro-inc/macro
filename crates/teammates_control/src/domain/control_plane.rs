//! [`ControlPlane`]: runs an [`AdminCommand`] in its area, in one
//! `teammates.admin` span, between two audit records.

use tracing::Instrument;
use uuid::Uuid;

use crate::domain::{
    Actor, AdminAudit, AdminCommand, AdminError, AdminOutcome, AuditRecord, RuntimeArea,
};

#[cfg(test)]
mod test;

/// The audit log and every area's handler.
pub struct ControlPlane<Audit, Runtime> {
    audit: Audit,
    runtime: Runtime,
}

impl<Audit: AdminAudit, Runtime: RuntimeArea> ControlPlane<Audit, Runtime> {
    /// The control plane over this audit log and these areas.
    pub fn new(audit: Audit, runtime: Runtime) -> Self {
        Self { audit, runtime }
    }

    /// Run `command`, sent by `actor`, in its area. It runs only once its
    /// `Requested` record is written; its `Finished` record follows. The
    /// span records the area, the command, what it acts on, the actor and
    /// how it ended.
    pub async fn run(
        &self,
        actor: Actor,
        command: AdminCommand,
    ) -> Result<AdminOutcome, AdminError> {
        let command_id = Uuid::now_v7();
        let area: &'static str = command.area().into();
        let name = command.command();
        let target = command.target();
        let reason = command.reason();
        let span = tracing::info_span!(
            "teammates.admin",
            command_id = %command_id,
            area,
            command = name,
            target = target.as_deref(),
            actor = actor.kind(),
            github_run_id = actor.run_id(),
            outcome = tracing::field::Empty,
        );
        let ran = async {
            self.audit
                .record(AuditRecord::Requested {
                    command_id,
                    actor,
                    area,
                    command: name,
                    target,
                    reason,
                })
                .await
                .map_err(|error| {
                    tracing::error!(error = ?error, "admin command not audited, so not run");
                    AdminError::Internal
                })?;
            let ran = self.dispatch(area, command).await;
            let outcome = match &ran {
                Ok(_) => "ok",
                Err(error) => error.kind(),
            };
            if let Err(error) = self
                .audit
                .record(AuditRecord::Finished {
                    command_id,
                    outcome,
                })
                .await
            {
                tracing::error!(error = ?error, "admin command's end not audited");
            }
            ran
        }
        .instrument(span.clone())
        .await;
        match &ran {
            Ok(_) => {
                span.record("outcome", "ok");
            }
            Err(error) => {
                span.record("outcome", error.kind());
                span.in_scope(|| tracing::warn!(error = %error, "admin command not done"));
            }
        }
        ran
    }

    async fn dispatch(
        &self,
        area: &'static str,
        command: AdminCommand,
    ) -> Result<AdminOutcome, AdminError> {
        match command {
            AdminCommand::Runtime(command) => {
                self.runtime.run(command).await.map(AdminOutcome::Runtime)
            }
            AdminCommand::Images(_)
            | AdminCommand::Hosts(_)
            | AdminCommand::Computers(_)
            | AdminCommand::Proxies(_)
            | AdminCommand::Mail(_)
            | AdminCommand::Agents(_) => Err(AdminError::NotYet {
                area: area.to_owned(),
            }),
        }
    }
}
