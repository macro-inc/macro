//! `teammates_admin computers`: the computers that match a search, one
//! computer's moves, moving it to another
//! host, an operator's retry, an agent teammate's environment handed over
//! again, and a wake, as the control plane's `computers` commands
//! (`POST /internal/admin`, with the operator key); the harness holds the
//! database and macrod's sockets.
//!
//! It prints ids, stages and outcomes only.

use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes_core::agent_redelivery::Revocation;
use hosted_runtimes_core::computer_admin::{
    ComputerCommand, ComputerFacts, ComputerOutcome, ComputerSearch, MAX_LISTED_COMPUTERS,
    MoveState, Teammate as TeammateRef,
};
use hosted_runtimes_core::ids::{ComputerId, HostId};
use macro_user_id::user_id::MacroUserIdStr;
use teammates_control_core::{AdminCommand, AdminOutcome};

use crate::cli::{Context, Exit, Failure, Outcome, parse_user_id};
use crate::confirm;
use crate::control_plane::ControlPlane;
use crate::table;

#[cfg(test)]
mod test;

/// Past the harness's wait for the replica holding macrod's socket.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, clap::Subcommand)]
pub enum ComputerCommandLine {
    /// The computers that match every filter given, newest first.
    List {
        /// On this host (`hosts list`).
        #[arg(long)]
        host: Option<HostId>,
        /// Owned by this team.
        #[arg(long)]
        team: Option<uuid::Uuid>,
        /// Running this agent teammate (`macro|<agent email>`).
        #[arg(long, value_parser = parse_user_id)]
        agent: Option<MacroUserIdStr<'static>>,
        /// Only hibernated (`true`) or only awake (`false`) computers.
        #[arg(long)]
        hibernated: Option<bool>,
        /// At most this many.
        #[arg(long, default_value_t = MAX_LISTED_COMPUTERS, value_parser = clap::value_parser!(u8).range(1..=i64::from(MAX_LISTED_COMPUTERS)))]
        limit: u8,
    },
    /// One computer: its host, image, runtime, status and setup.
    Show {
        /// The computer.
        computer: ComputerId,
    },
    /// A computer's moves, newest first.
    Moves {
        /// The computer.
        computer: ComputerId,
    },
    /// Move a computer to another host; the harness's move pass does the
    /// work (watch it with `moves`).
    Move {
        /// The computer.
        computer: ComputerId,
        /// The host's id (`hosts list`).
        #[arg(long)]
        to_host: HostId,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Retry a computer that gave up, as the operator (a later give-up
    /// still pages).
    Retry {
        /// The computer.
        computer: ComputerId,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Hand a running agent teammate its environment again (issued afresh
    /// for its running guest), so the guest installs it and restarts the
    /// agent. The agent's previous API key stops working once the agent
    /// reports online with the new one; its repository token and browser
    /// network key are replaced at once. Refused for a computer that isn't
    /// running, has no macrod connected, is being moved or upgraded, or
    /// whose agent is still starting for the first time.
    Redeliver {
        /// The agent teammate: its computer's id, or its user id
        /// (`macro|<agent email>`).
        agent: Teammate,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Wake an agent teammate's computer now.
    Wake {
        /// The agent teammate's user id (`macro|<agent email>`).
        #[arg(value_parser = parse_user_id)]
        agent: MacroUserIdStr<'static>,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// An agent teammate, by its computer or its account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teammate {
    /// Its computer's id.
    Computer(ComputerId),
    /// Its user id.
    Agent(MacroUserIdStr<'static>),
}

impl FromStr for Teammate {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(computer) = value.parse::<ComputerId>() {
            return Ok(Self::Computer(computer));
        }
        parse_user_id(value)
            .map(Self::Agent)
            .map_err(|_| "neither a computer id nor an agent user id".to_owned())
    }
}

impl From<Teammate> for TeammateRef {
    fn from(teammate: Teammate) -> Self {
        match teammate {
            Teammate::Computer(computer) => Self::Computer { computer },
            Teammate::Agent(agent) => Self::Agent {
                user_id: agent.as_ref().to_owned(),
            },
        }
    }
}

/// The control plane command for `redeliver`, confirmed with `confirm`.
fn redeliver(agent: Teammate, confirm: String) -> ComputerCommand {
    ComputerCommand::Redeliver {
        teammate: agent.into(),
        confirm,
    }
}

/// Run one `computers` subcommand.
pub async fn run(command: ComputerCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let command = match command {
        ComputerCommandLine::List {
            host,
            team,
            agent,
            hibernated,
            limit,
        } => ComputerCommand::List {
            search: ComputerSearch {
                host,
                team,
                agent: agent.map(Into::into),
                hibernated,
                limit: Some(limit),
            },
        },
        ComputerCommandLine::Show { computer } => ComputerCommand::Show { computer },
        ComputerCommandLine::Moves { computer } => ComputerCommand::Moves { computer },
        ComputerCommandLine::Move {
            computer,
            to_host,
            yes,
        } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Move computer {computer} to host {to_host}"),
                &computer.to_string(),
            )?;
            ComputerCommand::Move {
                confirm: computer,
                computer,
                to_host,
            }
        }
        ComputerCommandLine::Retry { computer, yes } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Retry computer {computer}"),
                &computer.to_string(),
            )?;
            ComputerCommand::Retry {
                confirm: computer,
                computer,
            }
        }
        ComputerCommandLine::Redeliver { agent, yes } => {
            let typed = TeammateRef::from(agent.clone()).typed();
            let confirm = confirm::confirmed(
                context.env,
                yes,
                "This issues the agent fresh credentials and restarts it",
                &typed,
            )?;
            redeliver(agent, confirm)
        }
        ComputerCommandLine::Wake { agent, yes } => {
            confirm::confirmed(
                context.env,
                yes,
                "Wake this agent's computer",
                agent.as_ref(),
            )?;
            ComputerCommand::Wake {
                user_id: agent.into(),
            }
        }
    };
    let outcome = match control_plane.run(&AdminCommand::Computers(command)).await? {
        AdminOutcome::Computers(outcome) => outcome,
        other => {
            return Err(Failure::failed(format!(
                "the harness answered another area's outcome: {other:?}"
            )));
        }
    };
    context.print(&outcome, |outcome| lines(outcome).join("\n"))?;
    if let ComputerOutcome::Redelivered {
        delivered: false, ..
    } = outcome
    {
        return Err(Failure::new(
            Exit::Conflict,
            rootcause::report!("the environment was not handed over"),
        ));
    }
    Ok(())
}

/// What an outcome prints, one line each.
fn lines(outcome: &ComputerOutcome) -> Vec<String> {
    match outcome {
        ComputerOutcome::Computers { computers } => vec![table::render(
            &[
                "COMPUTER",
                "TEAM",
                "HOST",
                "STATUS",
                "RUNTIME",
                "HIBERNATED",
                "CREATED",
            ],
            &computers
                .iter()
                .map(|computer| {
                    vec![
                        computer.id.to_string(),
                        computer.team_id.to_string(),
                        table::or_dash(computer.host),
                        format!("{:?}", computer.status),
                        runtime_label(
                            computer.runtime_version.as_deref(),
                            computer.runtime_bundle.as_deref(),
                        ),
                        if computer.hibernated { "yes" } else { "no" }.to_owned(),
                        table::or_dash(computer.created_at),
                    ]
                })
                .collect::<Vec<_>>(),
        )],
        ComputerOutcome::Computer { computer } => computer_lines(computer),
        ComputerOutcome::Moves { moves } => vec![table::render(
            &["MOVE", "FROM", "TO", "STAGE", "ROUNDS", "STARTED", "ERROR"],
            &moves
                .iter()
                .map(|moving| {
                    vec![
                        moving.id.clone(),
                        moving.from_host.to_string(),
                        moving.to_host.to_string(),
                        moving.stage.as_ref().to_owned(),
                        moving.rounds.to_string(),
                        moving.created_at.to_string(),
                        table::or_dash(moving.error.as_deref()),
                    ]
                })
                .collect::<Vec<_>>(),
        )],
        ComputerOutcome::Moving { moving } => vec![move_line(moving)],
        ComputerOutcome::Retried { computer, status } => {
            vec![format!("computer {computer} retried: {status:?}")]
        }
        ComputerOutcome::Redelivered {
            computer,
            generation,
            delivered,
            revocation,
        } => {
            let handed = if *delivered {
                "handed over"
            } else {
                "not handed over"
            };
            let previous_key = match revocation {
                Revocation::Pending => "revoked once the agent reports online with the new one",
                Revocation::Kept => "kept",
            };
            vec![format!(
                "computer {computer} generation {generation}: environment {handed}; previous API key {previous_key}"
            )]
        }
        ComputerOutcome::Wake { found } => vec![format!("wake: {found:?}")],
    }
}

/// One computer, and its first setup's milestones when they were recorded.
fn computer_lines(computer: &ComputerFacts) -> Vec<String> {
    let mut lines = vec![format!(
        "computer {} of team {}: {:?} on host {}, image {}, runtime {}, generation {}{}",
        computer.id,
        computer.team_id,
        computer.status,
        computer
            .host
            .map_or_else(|| "unknown".to_owned(), |host| host.to_string()),
        computer.image.as_deref().unwrap_or("none"),
        runtime_label(
            computer.runtime_version.as_deref(),
            computer.runtime_bundle.as_deref()
        ),
        computer
            .enrollment_generation
            .map_or_else(|| "none".to_owned(), |generation| generation.to_string()),
        if computer.hibernated {
            ", hibernated"
        } else {
            ""
        }
    )];
    if let Some(setup) = &computer.setup {
        let milestones = [
            ("provisioned", setup.provisioned_at),
            ("booting", setup.booting_at),
            ("connected", setup.connected_at),
            ("agent delivered", setup.agent_delivered_at),
            ("agent online", setup.agent_online_at),
        ];
        lines.push(format!("  setup: reserved {}", setup.reserved_at));
        lines.extend(milestones.iter().map(|(milestone, at)| {
            format!(
                "  {milestone}: {}",
                at.map_or_else(|| "not yet".to_owned(), |at| at.to_string())
            )
        }));
        if setup.waited_for_capacity {
            lines.push("  waited for host capacity".to_owned());
        }
    }
    lines
}

/// What a computer runs, for a person: the release and its bundle's short
/// commit, a bundle that is no release, or unknown.
pub(crate) fn runtime_label(release: Option<&str>, bundle: Option<&str>) -> String {
    let short = |commit: &str| commit.chars().take(7).collect::<String>();
    match (release, bundle) {
        (Some(release), Some(bundle)) => format!("{release} ({})", short(bundle)),
        (None, Some(bundle)) => format!("bundle {} (no release)", short(bundle)),
        (_, None) => "unknown".to_owned(),
    }
}

fn move_line(moving: &MoveState) -> String {
    let error = moving
        .error
        .as_ref()
        .map_or_else(String::new, |error| format!(" ({error})"));
    format!(
        "move {} of {}: {} -> {}, {}, {} rounds, started {}{error}",
        moving.id,
        moving.computer,
        moving.from_host,
        moving.to_host,
        moving.stage.as_ref(),
        moving.rounds,
        moving.created_at
    )
}
