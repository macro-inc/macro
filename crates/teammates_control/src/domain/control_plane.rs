//! [`ControlPlane`]: runs an [`AdminCommand`] in its area, in one
//! `teammates.admin` span.

use tracing::Instrument;

use crate::domain::{AdminCommand, AdminError, AdminOutcome, RuntimeArea};

/// Every area's handler.
pub struct ControlPlane<Runtime> {
    runtime: Runtime,
}

impl<Runtime: RuntimeArea> ControlPlane<Runtime> {
    /// The control plane over these areas.
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    /// Run `command` in its area. The span records the area, the command,
    /// what it acts on and how it ended.
    pub async fn run(&self, command: AdminCommand) -> Result<AdminOutcome, AdminError> {
        let area: &'static str = command.area().into();
        let target = command.target();
        let span = tracing::info_span!(
            "teammates.admin",
            area,
            command = command.command(),
            target = target.as_deref(),
            outcome = tracing::field::Empty,
        );
        let ran = async {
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
}
