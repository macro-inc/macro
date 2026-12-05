//! `teammates_admin agents`: list, show, remove on the owner's behalf, and
//! restart agent teammates, as the control plane's `agents` commands
//! (`POST /internal/admin`). Agents are shown by telemetry id and computer,
//! never by user id, and named by the computer or the user id typed here.

use std::time::Duration;

use hosted_runtimes::domain::ids::ComputerId;
use teammates_control::domain::areas::agents::{
    AgentCommand, AgentDetail, AgentOutcome, AgentRef, AgentSummary, AgentsOf, ExpectedAgent,
    RemovalPlan,
};
use teammates_control::domain::{AdminCommand, AdminOutcome};
use uuid::Uuid;

use crate::confirm;
use crate::control_plane::ControlPlane;

#[cfg(test)]
mod test;

/// A removal releases a computer, keys, a mailbox and a repository in turn.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, clap::Subcommand)]
pub enum AgentCommandLine {
    /// A team's agents, or the ones a person invited.
    List {
        /// The team.
        #[arg(long, conflicts_with = "owner", required_unless_present = "owner")]
        team: Option<Uuid>,
        /// The inviter's user id (`macro|<email>`).
        #[arg(long)]
        owner: Option<String>,
    },
    /// One agent: status, computer, runtime, image, mailbox and network.
    Show {
        /// Its computer's id, or its user id.
        agent: Agent,
    },
    /// Remove an agent on its owner's behalf, as removing it in Members
    /// does. Reads it first, and is refused if it changed since.
    Remove {
        /// Its computer's id, or its user id.
        agent: Agent,
        /// Why, for the audit trail.
        #[arg(long)]
        reason: String,
        /// Show what would be released; change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Restart an agent: wake its computer, or hand the running agent its
    /// environment again.
    Restart {
        /// Its computer's id, or its user id.
        agent: Agent,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// An agent as typed: a computer id, or a user id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent(pub AgentRef);

impl std::str::FromStr for Agent {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(computer) = value.parse::<Uuid>() {
            return Ok(Self(AgentRef::Computer {
                computer: ComputerId::new_from_uuid(computer),
            }));
        }
        if value.starts_with("macro|") {
            return Ok(Self(AgentRef::Agent {
                user_id: value.to_owned(),
            }));
        }
        Err("neither a computer id nor a user id (macro|...)".to_owned())
    }
}

/// The command for `list`.
fn list(team: Option<Uuid>, owner: Option<String>) -> Result<AgentCommand, rootcause::Report> {
    let of = match (team, owner) {
        (Some(team), None) => AgentsOf::Team { team },
        (None, Some(user_id)) => AgentsOf::Owner { user_id },
        _ => return Err(rootcause::report!("give --team or --owner")),
    };
    Ok(AgentCommand::List { of })
}

/// The command for `remove`, decided from `read`.
fn remove(
    agent: AgentRef,
    read: &AgentSummary,
    reason: String,
    confirm: String,
    dry_run: bool,
) -> AgentCommand {
    AgentCommand::Remove {
        agent,
        expected: ExpectedAgent::Read { read: read.read() },
        reason,
        confirm,
        dry_run,
    }
}

/// Run one `agents` subcommand.
pub async fn run(command: AgentCommandLine) -> Result<(), rootcause::Report> {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    match command {
        AgentCommandLine::List { team, owner } => {
            match agents(&control_plane, list(team, owner)?).await? {
                AgentOutcome::Agents { agents } if agents.is_empty() => println!("no agents"),
                AgentOutcome::Agents { agents } => {
                    for agent in &agents {
                        println!("{}", summary_line(agent));
                    }
                }
                other => return Err(unexpected(&other)),
            }
        }
        AgentCommandLine::Show { agent } => {
            let detail = show(&control_plane, agent.0).await?;
            for line in detail_lines(&detail) {
                println!("{line}");
            }
        }
        AgentCommandLine::Remove {
            agent,
            reason,
            dry_run,
            yes,
        } => {
            let read = show(&control_plane, agent.0.clone()).await?.agent;
            let typed = agent.0.typed();
            let confirm = if yes || dry_run {
                typed
            } else {
                confirm::answer(
                    &format!(
                        "Remove agent {} ({:?}) and release its computer, keys, mailbox and repository",
                        read.id, read.status
                    ),
                    &typed,
                )?
            };
            match agents(
                &control_plane,
                remove(agent.0, &read, reason, confirm, dry_run),
            )
            .await?
            {
                AgentOutcome::WouldRemove { plan } => {
                    println!("would remove: {}", plan_line(&plan));
                }
                AgentOutcome::Removed { plan } => println!("removed: {}", plan_line(&plan)),
                other => return Err(unexpected(&other)),
            }
        }
        AgentCommandLine::Restart { agent, yes } => {
            let typed = agent.0.typed();
            let confirm = if yes {
                typed
            } else {
                confirm::answer("Restart this agent", &typed)?
            };
            match agents(
                &control_plane,
                AgentCommand::Restart {
                    agent: agent.0,
                    confirm,
                },
            )
            .await?
            {
                AgentOutcome::Restarted {
                    found,
                    redelivered,
                    revocation,
                } => {
                    println!(
                        "wake: {found:?}; environment {}{}",
                        match redelivered {
                            Some(true) => "handed over",
                            Some(false) => "not handed over",
                            None => "handed over once it is up",
                        },
                        revocation.map_or_else(String::new, |revocation| format!(
                            "; previous API key {}",
                            revocation.as_ref()
                        ))
                    );
                    if redelivered == Some(false) {
                        return Err(rootcause::report!("the environment was not handed over"));
                    }
                }
                other => return Err(unexpected(&other)),
            }
        }
    }
    Ok(())
}

async fn agents(
    control_plane: &ControlPlane,
    command: AgentCommand,
) -> Result<AgentOutcome, rootcause::Report> {
    match control_plane.run(&AdminCommand::Agents(command)).await? {
        AdminOutcome::Agents(outcome) => Ok(outcome),
        other => Err(rootcause::report!(
            "the harness answered another area's outcome: {other:?}"
        )),
    }
}

async fn show(
    control_plane: &ControlPlane,
    agent: AgentRef,
) -> Result<AgentDetail, rootcause::Report> {
    match agents(control_plane, AgentCommand::Show { agent }).await? {
        AgentOutcome::Agent { agent } => Ok(*agent),
        other => Err(unexpected(&other)),
    }
}

fn unexpected(outcome: &AgentOutcome) -> rootcause::Report {
    rootcause::report!("the harness answered another command's outcome: {outcome:?}")
}

fn summary_line(agent: &AgentSummary) -> String {
    format!(
        "{} team {} computer {} {:?} since {}",
        agent.id,
        agent.team_id,
        agent
            .computer
            .map_or_else(|| "none".to_owned(), |computer| computer.to_string()),
        agent.status,
        agent.created_at
    )
}

fn detail_lines(detail: &AgentDetail) -> Vec<String> {
    let mut lines = vec![summary_line(&detail.agent)];
    if let Some(computer) = &detail.computer {
        lines.push(format!(
            "  computer {:?} on host {}, image {}, runtime {}{}",
            computer.status,
            computer
                .host
                .map_or_else(|| "unknown".to_owned(), |host| host.to_string()),
            computer.image.as_deref().unwrap_or("none"),
            computer.runtime_version.as_deref().unwrap_or("the image's"),
            if computer.hibernated {
                ", hibernated"
            } else {
                ""
            }
        ));
    }
    lines.push(format!(
        "  mailbox {:?}; browser {}",
        detail.mailbox,
        if detail.residential {
            "residential"
        } else {
            "direct"
        }
    ));
    lines
}

fn plan_line(plan: &RemovalPlan) -> String {
    let mut parts = Vec::new();
    if let Some(computer) = plan.computer {
        parts.push(format!("computer {computer}"));
    }
    for (released, what) in [
        (plan.keys, "keys"),
        (plan.connections, "connections"),
        (plan.mailbox, "mailbox"),
        (plan.repository, "repository"),
        (plan.seat, "membership and seat"),
    ] {
        if released {
            parts.push(what.to_owned());
        }
    }
    format!("agent {}: {}", plan.agent.id, parts.join(", "))
}
