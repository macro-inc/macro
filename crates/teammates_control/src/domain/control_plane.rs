//! [`ControlPlane`]: runs an [`AdminCommand`] in its area, in one
//! `teammates.admin` span, between two audit records.

use hosted_runtimes::domain::runtime_admin::{
    AbandonedBy, RuntimeAbandonment, RuntimeCommandKind, RuntimeOutcome,
};
use hosted_runtimes::domain::runtime_update::{AbandonReason, RuntimeUpdateOutcome};
use tracing::Instrument;
use uuid::Uuid;

use crate::domain::areas::agents::{AgentCommand, AgentOutcome};
use crate::domain::areas::computers::{ComputerCommand, ComputerOutcome};
use crate::domain::areas::hosts::{HostCommand, HostOutcome};
use crate::domain::areas::images::{ImagesCommand, ImagesOutcome};
use crate::domain::areas::mail::{MailCommand, MailOutcome};
use crate::domain::areas::proxies::{ProxyCommand, ProxyOutcome};
use crate::domain::{
    Actor, AdminAudit, AdminCommand, AdminCommandKind, AdminCommands, AdminError, AdminOutcome,
    AgentsArea, AuditRecord, ComputersArea, HostsArea, ImagesArea, MailArea, ProxiesArea,
    RuntimeArea,
};

#[cfg(test)]
mod test;

/// An area this service does not serve yet: every command in it is
/// [`AdminError::NotYet`]. [`ControlPlane::new`] starts every area but
/// `runtime` as one, and `with_<area>` sets its handler, so composing one
/// area changes no other area's code or tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unbuilt;

fn not_yet<Outcome>(area: &str) -> Result<Outcome, AdminError> {
    Err(AdminError::NotYet {
        area: area.to_owned(),
    })
}

impl ImagesArea for Unbuilt {
    async fn run(&self, _command: ImagesCommand) -> Result<ImagesOutcome, AdminError> {
        not_yet("images")
    }
}

impl HostsArea for Unbuilt {
    async fn run(&self, _command: HostCommand) -> Result<HostOutcome, AdminError> {
        not_yet("hosts")
    }
}

impl ComputersArea for Unbuilt {
    async fn run(&self, _command: ComputerCommand) -> Result<ComputerOutcome, AdminError> {
        not_yet("computers")
    }
}

impl ProxiesArea for Unbuilt {
    async fn run(&self, _command: ProxyCommand) -> Result<ProxyOutcome, AdminError> {
        not_yet("proxies")
    }
}

impl MailArea for Unbuilt {
    async fn run(&self, _command: MailCommand) -> Result<MailOutcome, AdminError> {
        not_yet("mail")
    }
}

impl AgentsArea for Unbuilt {
    async fn run(&self, _command: AgentCommand) -> Result<AgentOutcome, AdminError> {
        not_yet("agents")
    }
}

/// The audit log and every area's handler.
pub struct ControlPlane<
    Audit,
    Runtime,
    Images = Unbuilt,
    Hosts = Unbuilt,
    Computers = Unbuilt,
    Proxies = Unbuilt,
    Mail = Unbuilt,
    Agents = Unbuilt,
> {
    audit: Audit,
    runtime: Runtime,
    images: Images,
    hosts: Hosts,
    computers: Computers,
    proxies: Proxies,
    mail: Mail,
    agents: Agents,
}

impl<Audit, Runtime> ControlPlane<Audit, Runtime> {
    /// The control plane over this audit log and the runtime area; every
    /// other area is [`Unbuilt`] until its `with_<area>` sets it.
    pub fn new(audit: Audit, runtime: Runtime) -> Self {
        Self {
            audit,
            runtime,
            images: Unbuilt,
            hosts: Unbuilt,
            computers: Unbuilt,
            proxies: Unbuilt,
            mail: Unbuilt,
            agents: Unbuilt,
        }
    }
}

impl<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
    ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
{
    /// This control plane with `images` serving the images area.
    pub fn with_images<Next>(
        self,
        images: Next,
    ) -> ControlPlane<Audit, Runtime, Next, Hosts, Computers, Proxies, Mail, Agents> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images,
            hosts: self.hosts,
            computers: self.computers,
            proxies: self.proxies,
            mail: self.mail,
            agents: self.agents,
        }
    }

    /// This control plane with `hosts` serving the hosts area.
    pub fn with_hosts<Next>(
        self,
        hosts: Next,
    ) -> ControlPlane<Audit, Runtime, Images, Next, Computers, Proxies, Mail, Agents> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images: self.images,
            hosts,
            computers: self.computers,
            proxies: self.proxies,
            mail: self.mail,
            agents: self.agents,
        }
    }

    /// This control plane with `computers` serving the computers area.
    pub fn with_computers<Next>(
        self,
        computers: Next,
    ) -> ControlPlane<Audit, Runtime, Images, Hosts, Next, Proxies, Mail, Agents> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images: self.images,
            hosts: self.hosts,
            computers,
            proxies: self.proxies,
            mail: self.mail,
            agents: self.agents,
        }
    }

    /// This control plane with `proxies` serving the proxies area.
    pub fn with_proxies<Next>(
        self,
        proxies: Next,
    ) -> ControlPlane<Audit, Runtime, Images, Hosts, Computers, Next, Mail, Agents> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images: self.images,
            hosts: self.hosts,
            computers: self.computers,
            proxies,
            mail: self.mail,
            agents: self.agents,
        }
    }

    /// This control plane with `mail` serving the mail area.
    pub fn with_mail<Next>(
        self,
        mail: Next,
    ) -> ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Next, Agents> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images: self.images,
            hosts: self.hosts,
            computers: self.computers,
            proxies: self.proxies,
            mail,
            agents: self.agents,
        }
    }

    /// This control plane with `agents` serving the agents area.
    pub fn with_agents<Next>(
        self,
        agents: Next,
    ) -> ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Next> {
        ControlPlane {
            audit: self.audit,
            runtime: self.runtime,
            images: self.images,
            hosts: self.hosts,
            computers: self.computers,
            proxies: self.proxies,
            mail: self.mail,
            agents,
        }
    }
}

impl<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
    ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
where
    Audit: AdminAudit,
    Runtime: RuntimeArea,
    Images: ImagesArea,
    Hosts: HostsArea,
    Computers: ComputersArea,
    Proxies: ProxiesArea,
    Mail: MailArea,
    Agents: AgentsArea,
{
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
        let dry_run = command.dry_run();
        let span = tracing::info_span!(
            "teammates.admin",
            command_id = %command_id,
            area,
            command = name,
            target = target.as_deref(),
            reason,
            dry_run,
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
                    dry_run,
                })
                .await
                .map_err(|error| {
                    tracing::error!(error = ?error, "admin command not audited, so not run");
                    AdminError::Internal
                })?;
            let ran = self.dispatch(command).await;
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

    async fn dispatch(&self, command: AdminCommand) -> Result<AdminOutcome, AdminError> {
        match command {
            AdminCommand::Runtime(command) => {
                let outcome = self.runtime.run(command).await?;
                self.with_abandonment(outcome)
                    .await
                    .map(AdminOutcome::Runtime)
            }
            AdminCommand::Images(command) => {
                self.images.run(command).await.map(AdminOutcome::Images)
            }
            AdminCommand::Hosts(command) => self.hosts.run(command).await.map(AdminOutcome::Hosts),
            AdminCommand::Computers(command) => self
                .computers
                .run(command)
                .await
                .map(AdminOutcome::Computers),
            AdminCommand::Proxies(command) => {
                self.proxies.run(command).await.map(AdminOutcome::Proxies)
            }
            AdminCommand::Mail(command) => self.mail.run(command).await.map(AdminOutcome::Mail),
            AdminCommand::Agents(command) => {
                self.agents.run(command).await.map(AdminOutcome::Agents)
            }
        }
    }
}

impl<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
    ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
where
    Audit: AdminAudit,
{
    /// An abandoned update's status with who abandoned it, why and when,
    /// from this log: the runtime area knows only that it was.
    async fn with_abandonment(
        &self,
        outcome: RuntimeOutcome,
    ) -> Result<RuntimeOutcome, AdminError> {
        let RuntimeOutcome::Status {
            id,
            result: Some(RuntimeUpdateOutcome::Abandoned),
            refusal,
            abandonment: None,
        } = outcome
        else {
            return Ok(outcome);
        };
        let requested = self
            .audit
            .first_done(
                AdminCommandKind::Runtime.into(),
                RuntimeCommandKind::Abandon.into(),
                &id.to_string(),
            )
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "the audit log could not be read");
                AdminError::Internal
            })?;
        // No record when the abandon's end was not audited.
        let abandonment = match requested {
            None => None,
            Some(requested) => {
                let reason = requested
                    .reason
                    .as_deref()
                    .and_then(|reason| reason.parse::<AbandonReason>().ok())
                    .ok_or_else(|| {
                        tracing::error!("an audited abandon has no abandon reason");
                        AdminError::Internal
                    })?;
                let by = match requested.actor {
                    Actor::Operator => AbandonedBy::Operator,
                    Actor::GithubRun { run_id } => AbandonedBy::GithubRun { run_id },
                };
                Some(RuntimeAbandonment {
                    by,
                    reason,
                    at: requested.at,
                })
            }
        };
        Ok(RuntimeOutcome::Status {
            id,
            result: Some(RuntimeUpdateOutcome::Abandoned),
            refusal,
            abandonment,
        })
    }
}

impl<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents> AdminCommands
    for ControlPlane<Audit, Runtime, Images, Hosts, Computers, Proxies, Mail, Agents>
where
    Audit: AdminAudit,
    Runtime: RuntimeArea,
    Images: ImagesArea,
    Hosts: HostsArea,
    Computers: ComputersArea,
    Proxies: ProxiesArea,
    Mail: MailArea,
    Agents: AgentsArea,
{
    async fn run(&self, actor: Actor, command: AdminCommand) -> Result<AdminOutcome, AdminError> {
        ControlPlane::run(self, actor, command).await
    }
}
