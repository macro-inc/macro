//! `teammates_admin agents`: list, show, create and remove on the owner's
//! behalf, and restart agent teammates, as the control plane's `agents`
//! commands (`POST /internal/admin`). Agents are shown by telemetry id and
//! computer, never by user id, and named by the computer or the user id
//! typed here.

use std::time::Duration;

use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::models::PurchaseKey;
use macro_user_id::user_id::MacroUserIdStr;
use teammates_control_core::areas::agents::{
    AgentCommand, AgentDetail, AgentOutcome, AgentRef, AgentSummary, AgentsOf, CreatedAgent,
    CreationPlan, CreationReason, ExpectedAgent, RemovalPlan, RemovalReason,
};
use teammates_control_core::{AdminCommand, AdminOutcome};
use uuid::Uuid;

use crate::cli::{Context, Exit, Failure, Outcome, parse_user_id};
use crate::confirm;
use crate::control_plane::ControlPlane;
use crate::table;

#[cfg(test)]
mod test;

/// A removal releases a computer, keys, a mailbox and a repository in turn;
/// an invite makes them and buys the computer.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, clap::Subcommand)]
pub enum AgentCommandLine {
    /// A team's agents, or the ones a person invited.
    List {
        /// The team.
        #[arg(long, conflicts_with = "owner", required_unless_present = "owner")]
        team: Option<Uuid>,
        /// The inviter: their email, or their user id (`macro|<email>`).
        #[arg(long, value_parser = owner_user_id)]
        owner: Option<MacroUserIdStr<'static>>,
    },
    /// One agent: status, computer, runtime, image, mailbox and network.
    Show {
        /// Its computer's id, or its user id.
        agent: Agent,
    },
    /// Create an agent on its owner's behalf, as inviting it in Members
    /// does: it joins their team as theirs, and its computer is bought on
    /// their plan.
    Create {
        /// The owner: their email, or their user id (`macro|<email>`).
        #[arg(long, value_parser = owner_user_id)]
        owner: MacroUserIdStr<'static>,
        /// Its display name.
        #[arg(long)]
        name: String,
        /// The owner's team, if you know it: refused if they are on another.
        #[arg(long)]
        team: Option<Uuid>,
        /// Why, for the audit log: a closed set, never free text.
        #[arg(long, value_enum)]
        reason: CreateReason,
        /// What it is responsible for; left out, it asks its owner.
        #[arg(long, default_value = "")]
        job: String,
        /// The purchase key an earlier run printed, to retry it without a
        /// second agent; a new one otherwise.
        #[arg(long, value_parser = |value: &str| PurchaseKey::try_new(value.to_owned()))]
        purchase_key: Option<PurchaseKey>,
        /// Check the owner and their team; create nothing.
        #[arg(long)]
        dry_run: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Remove an agent on its owner's behalf, as removing it in Members
    /// does. Reads it first, and is refused if it changed since.
    Remove {
        /// Its computer's id, or its user id.
        agent: Agent,
        /// Why, for the audit log: a closed set, never free text.
        #[arg(long, value_enum)]
        reason: Reason,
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

/// Why an agent is removed, as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Reason {
    /// Its owner's or team's use of it ended.
    SeatEnded,
    /// It misbehaves.
    Misbehaving,
    /// It is removed to be invited again.
    Recreate,
    /// None of these.
    Other,
}

impl From<Reason> for RemovalReason {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::SeatEnded => Self::SeatEnded,
            Reason::Misbehaving => Self::Misbehaving,
            Reason::Recreate => Self::Recreate,
            Reason::Other => Self::Other,
        }
    }
}

/// Why an agent is created, as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CreateReason {
    /// It was removed and is invited again.
    Recreate,
    /// None of these.
    Other,
}

impl From<CreateReason> for CreationReason {
    fn from(reason: CreateReason) -> Self {
        match reason {
            CreateReason::Recreate => Self::Recreate,
            CreateReason::Other => Self::Other,
        }
    }
}

/// An agent as typed: a computer id, or a user id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent(pub AgentRef);

impl std::str::FromStr for Agent {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(computer) = value.parse::<ComputerId>() {
            return Ok(Self(AgentRef::Computer { computer }));
        }
        parse_user_id(value)
            .map(|user_id| {
                Self(AgentRef::Agent {
                    user_id: user_id.into(),
                })
            })
            .map_err(|_| "neither a computer id nor a user id (macro|...)".to_owned())
    }
}

/// The command for `list`.
fn list(
    team: Option<Uuid>,
    owner: Option<MacroUserIdStr<'static>>,
) -> Result<AgentCommand, Failure> {
    let of = match (team, owner) {
        (Some(team), None) => AgentsOf::Team { team },
        (None, Some(owner)) => AgentsOf::Owner {
            user_id: owner.into(),
        },
        _ => {
            return Err(Failure::new(
                Exit::Usage,
                rootcause::report!("give --team or --owner"),
            ));
        }
    };
    Ok(AgentCommand::List { of })
}

/// An inviter's user id from what the operator typed: a user id as is, an
/// email as the user id it signs in as.
fn owner_user_id(owner: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    parse_user_id(owner)
        .or_else(|_| MacroUserIdStr::try_from_email(owner))
        .map_err(|_| "expected an email or a user id (macro|<email>)")
}

/// What `create` sends, before its confirmation: the owner as a user id,
/// and a new purchase key unless one is retried.
struct Creation {
    owner: String,
    team: Option<Uuid>,
    name: String,
    job: String,
    reason: CreateReason,
    purchase_key: String,
}

impl Creation {
    fn new(
        owner: MacroUserIdStr<'static>,
        team: Option<Uuid>,
        name: String,
        job: String,
        reason: CreateReason,
        purchase_key: Option<PurchaseKey>,
    ) -> Self {
        Self {
            owner: owner.into(),
            team,
            name,
            job,
            reason,
            purchase_key: purchase_key.map_or_else(
                || format!("operator-{}", Uuid::now_v7().simple()),
                |key| key.as_str().to_owned(),
            ),
        }
    }

    fn command(self, confirm: String, dry_run: bool) -> AgentCommand {
        AgentCommand::Create {
            owner: self.owner,
            team: self.team,
            name: self.name,
            job_description: self.job,
            reason: self.reason.into(),
            purchase_key: self.purchase_key,
            confirm,
            dry_run,
        }
    }
}

/// The command for `remove`, decided from `read`.
fn remove(
    agent: AgentRef,
    read: &AgentSummary,
    reason: Reason,
    confirm: String,
    dry_run: bool,
) -> AgentCommand {
    AgentCommand::Remove {
        agent,
        expected: ExpectedAgent::Read { read: read.read() },
        reason: reason.into(),
        confirm,
        dry_run,
    }
}

/// Run one `agents` subcommand.
pub async fn run(command: AgentCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let outcome = match command {
        AgentCommandLine::List { team, owner } => {
            agents(&control_plane, list(team, owner)?).await?
        }
        AgentCommandLine::Show { agent } => {
            agents(&control_plane, AgentCommand::Show { agent: agent.0 }).await?
        }
        AgentCommandLine::Create {
            owner,
            name,
            team,
            reason,
            job,
            purchase_key,
            dry_run,
            yes,
        } => {
            let creation = Creation::new(owner, team, name, job, reason, purchase_key);
            let confirm = if dry_run {
                creation.owner.clone()
            } else {
                confirm::confirmed(
                    context.env,
                    yes,
                    &format!(
                        "Create agent {:?} for this owner, on their team and plan, buying its computer (purchase key {})",
                        creation.name, creation.purchase_key
                    ),
                    &creation.owner,
                )?
            };
            if !dry_run {
                // Before sending, so a run that times out can be retried.
                eprintln!(
                    "purchase key {}: rerun with --purchase-key to retry without a second agent",
                    creation.purchase_key
                );
            }
            agents(&control_plane, creation.command(confirm, dry_run)).await?
        }
        AgentCommandLine::Remove {
            agent,
            reason,
            dry_run,
            yes,
        } => {
            if !dry_run {
                confirm::require_terminal(yes)?;
            }
            let read = show(&control_plane, agent.0.clone()).await?.agent;
            let typed = agent.0.typed();
            let confirm = if dry_run {
                typed
            } else {
                confirm::confirmed(
                    context.env,
                    yes,
                    &format!(
                        "Remove agent {} ({:?}) and release its computer, keys, mailbox and repository",
                        read.id, read.status
                    ),
                    &typed,
                )?
            };
            agents(
                &control_plane,
                remove(agent.0, &read, reason, confirm, dry_run),
            )
            .await?
        }
        AgentCommandLine::Restart { agent, yes } => {
            let confirm =
                confirm::confirmed(context.env, yes, "Restart this agent", &agent.0.typed())?;
            agents(
                &control_plane,
                AgentCommand::Restart {
                    agent: agent.0,
                    confirm,
                },
            )
            .await?
        }
    };
    context.print(&outcome, human)?;
    if let AgentOutcome::Restarted {
        redelivered: Some(false),
        ..
    } = outcome
    {
        return Err(Failure::new(
            Exit::Conflict,
            rootcause::report!("the environment was not handed over"),
        ));
    }
    Ok(())
}

async fn agents(
    control_plane: &ControlPlane,
    command: AgentCommand,
) -> Result<AgentOutcome, Failure> {
    match control_plane.run(&AdminCommand::Agents(command)).await? {
        AdminOutcome::Agents(outcome) => Ok(outcome),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

async fn show(control_plane: &ControlPlane, agent: AgentRef) -> Result<AgentDetail, Failure> {
    match agents(control_plane, AgentCommand::Show { agent }).await? {
        AgentOutcome::Agent { agent } => Ok(*agent),
        other => Err(Failure::failed(format!(
            "the harness answered another command's outcome: {other:?}"
        ))),
    }
}

/// An outcome as people read it.
fn human(outcome: &AgentOutcome) -> String {
    match outcome {
        AgentOutcome::Agents { agents } => agents_table(agents),
        AgentOutcome::Agent { agent } => detail(agent),
        AgentOutcome::WouldCreate { plan } => {
            format!("dry run: nothing changed; {}", creation_line(plan))
        }
        AgentOutcome::Created { agent } => created(agent),
        AgentOutcome::WouldRemove { plan } => {
            format!(
                "dry run: nothing changed; removing would release {}",
                plan_line(plan)
            )
        }
        AgentOutcome::Removed { plan } => format!("removed; released {}", plan_line(plan)),
        AgentOutcome::Restarted {
            found,
            redelivered,
            revocation,
        } => format!(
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
        ),
    }
}

fn agents_table(agents: &[AgentSummary]) -> String {
    table::render(
        &[
            "AGENT",
            "TEAM",
            "COMPUTER",
            "STATUS",
            "CREATED",
            "FIRST_ONLINE",
        ],
        &agents
            .iter()
            .map(|agent| {
                vec![
                    agent.id.clone(),
                    agent.team_id.to_string(),
                    table::or_dash(agent.computer),
                    format!("{:?}", agent.status),
                    agent.created_at.to_string(),
                    table::or_dash(agent.first_online_at),
                ]
            })
            .collect::<Vec<_>>(),
    )
}

fn detail(detail: &AgentDetail) -> String {
    let mut rows = vec![vec!["mailbox".to_owned(), format!("{:?}", detail.mailbox)]];
    rows.push(vec![
        "browser".to_owned(),
        if detail.residential {
            "residential"
        } else {
            "direct"
        }
        .to_owned(),
    ]);
    rows.push(vec![
        "generation".to_owned(),
        table::or_dash(detail.generation),
    ]);
    if let Some(computer) = &detail.computer {
        rows.push(vec![
            "computer status".to_owned(),
            format!("{:?}", computer.status),
        ]);
        rows.push(vec!["host".to_owned(), table::or_dash(computer.host)]);
        rows.push(vec![
            "image".to_owned(),
            table::or_dash(computer.image.as_deref()),
        ]);
        rows.push(vec![
            "runtime".to_owned(),
            crate::computers::runtime_label(
                computer.runtime_version.as_deref(),
                computer.runtime_bundle.as_deref(),
            ),
        ]);
        rows.push(vec![
            "hibernated".to_owned(),
            computer.hibernated.to_string(),
        ]);
    }
    format!(
        "{}\n\n{}",
        agents_table(std::slice::from_ref(&detail.agent)),
        table::render(&["FIELD", "VALUE"], &rows)
    )
}

fn creation_line(plan: &CreationPlan) -> String {
    format!(
        "creating would invite {:?} into team {} as the owner's (purchase key {})",
        plan.name, plan.team_id, plan.purchase_key
    )
}

fn created(agent: &CreatedAgent) -> String {
    format!(
        "created\n\n{}",
        table::render(
            &[
                "AGENT",
                "TEAM",
                "COMPUTER",
                "STATUS",
                "CREATED",
                "PURCHASE_KEY"
            ],
            &[vec![
                agent.id.clone(),
                agent.team_id.to_string(),
                table::or_dash(agent.computer),
                format!("{:?}", agent.status),
                agent.created_at.to_string(),
                agent.purchase_key.clone(),
            ]],
        )
    )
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
