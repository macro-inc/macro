//! `teammates_admin computers`: one computer's moves, moving it to another
//! host, an operator's retry, an agent teammate's environment handed over
//! again, and a wake, as the control plane's `computers` commands
//! (`POST /internal/admin`, with the operator key); the harness holds the
//! database and macrod's sockets.
//!
//! It prints ids, stages and outcomes only.

use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes::domain::agent_redelivery::Revocation;
use hosted_runtimes::domain::computer_admin::{
    ComputerCommand, ComputerOutcome, MoveState, Teammate as TeammateRef,
};
use hosted_runtimes::domain::ids::{ComputerId, HostId};
use macro_user_id::user_id::MacroUserIdStr;
use teammates_control::domain::{AdminCommand, AdminOutcome};

use crate::confirm;
use crate::control_plane::ControlPlane;

#[cfg(test)]
mod test;

/// Past the harness's wait for the replica holding macrod's socket.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, clap::Subcommand)]
pub enum ComputerCommandLine {
    /// One computer: its host, image, runtime and status.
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
        agent: String,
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
        if let Ok(computer) = value.parse::<uuid::Uuid>() {
            return Ok(Self::Computer(ComputerId::new_from_uuid(computer)));
        }
        MacroUserIdStr::try_from(value.to_owned())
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

/// Ask for the typed `id` unless `yes`; what was typed, for the handler to
/// check.
fn confirmation(yes: bool, what: &str, id: &str) -> Result<String, rootcause::Report> {
    if yes {
        return Ok(id.to_owned());
    }
    confirm::answer(what, id)
}

/// The typed computer id, for a command whose handler checks it.
fn typed_computer(
    yes: bool,
    what: &str,
    computer: ComputerId,
) -> Result<ComputerId, rootcause::Report> {
    confirmation(yes, what, &computer.to_string())?
        .parse::<uuid::Uuid>()
        .map(ComputerId::new_from_uuid)
        .map_err(|_| rootcause::report!("not confirmed: nothing changed"))
}

/// Run one `computers` subcommand.
pub async fn run(command: ComputerCommandLine) -> Result<(), rootcause::Report> {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    let command = match command {
        ComputerCommandLine::Show { computer } => ComputerCommand::Show { computer },
        ComputerCommandLine::Moves { computer } => ComputerCommand::Moves { computer },
        ComputerCommandLine::Move {
            computer,
            to_host,
            yes,
        } => ComputerCommand::Move {
            confirm: typed_computer(
                yes,
                &format!("Move computer {computer} to host {to_host}"),
                computer,
            )?,
            computer,
            to_host,
        },
        ComputerCommandLine::Retry { computer, yes } => ComputerCommand::Retry {
            confirm: typed_computer(yes, &format!("Retry computer {computer}"), computer)?,
            computer,
        },
        ComputerCommandLine::Redeliver { agent, yes } => {
            let typed = TeammateRef::from(agent.clone()).typed();
            let confirm = confirmation(
                yes,
                "This issues the agent fresh credentials and restarts it",
                &typed,
            )?;
            redeliver(agent, confirm)
        }
        ComputerCommandLine::Wake { agent } => ComputerCommand::Wake { user_id: agent },
    };
    let outcome = match control_plane.run(&AdminCommand::Computers(command)).await? {
        AdminOutcome::Computers(outcome) => outcome,
        other => {
            return Err(rootcause::report!(
                "the harness answered another area's outcome: {other:?}"
            ));
        }
    };
    for line in lines(&outcome) {
        println!("{line}");
    }
    if let ComputerOutcome::Redelivered {
        delivered: false, ..
    } = outcome
    {
        return Err(rootcause::report!("the environment was not handed over"));
    }
    Ok(())
}

/// What an outcome prints, one line each.
fn lines(outcome: &ComputerOutcome) -> Vec<String> {
    match outcome {
        ComputerOutcome::Computer { computer } => vec![format!(
            "computer {} of team {}: {:?} on host {}, image {}, runtime {}, generation {}{}",
            computer.id,
            computer.team_id,
            computer.status,
            computer
                .host
                .map_or_else(|| "unknown".to_owned(), |host| host.to_string()),
            computer.image.as_deref().unwrap_or("none"),
            computer.runtime_version.as_deref().unwrap_or("the image's"),
            computer
                .enrollment_generation
                .map_or_else(|| "none".to_owned(), |generation| generation.to_string()),
            if computer.hibernated {
                ", hibernated"
            } else {
                ""
            }
        )],
        ComputerOutcome::Moves { moves } if moves.is_empty() => vec!["no moves".to_owned()],
        ComputerOutcome::Moves { moves } => moves.iter().map(move_line).collect(),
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
