//! `teammates_admin mail`: agent teammates' mailboxes at the mail provider,
//! whose one account serves every environment, as the control plane's
//! `mail` commands (`POST /internal/admin`, with the operator key). The
//! harness forwards them to email_service, which holds the provider key.
//! Prints ids, times and counts only, never mail.

use std::time::Duration;

use agent_mailbox_core::models::ProviderMailboxId;
use clap::builder::TypedValueParser;
use macro_user_id::user_id::MacroUserIdStr;
use teammates_control_core::areas::mail::{
    MailCommand, MailOutcome, MailboxOwnership, MailboxView, NewestMail,
};
use teammates_control_core::{AdminCommand, AdminOutcome};

use crate::cli::{Context, Failure, Outcome, parse_user_id};
use crate::confirm;
use crate::control_plane::ControlPlane;

#[cfg(test)]
mod test;

/// Longer than email_service takes to read every mailbox's newest message.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(150);

#[derive(Debug, clap::Subcommand)]
pub enum MailCommandLine {
    /// Every mailbox the provider account holds: whose it is (this
    /// environment's agent, another environment's, an orphan of this
    /// environment, or untagged), when it was made, its message count and its
    /// newest mail.
    List,
    /// Delete a removed agent's mailbox and its mail, as removing the agent
    /// does, when its removal could not. Only this environment's agents no
    /// longer seated (a seated one's would be made again); the agent id is
    /// typed to confirm.
    Release {
        /// The agent's user id, `macro|<email>`.
        #[arg(value_parser = parse_user_id)]
        agent: MacroUserIdStr<'static>,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Delete a mailbox this environment made that none of its agents holds.
    /// Refuses any other (this environment's agents', another environment's,
    /// untagged ones, or one made in the last ten minutes); the id is typed
    /// to confirm.
    DeleteOrphan {
        /// The provider's mailbox id.
        #[arg(value_parser = clap::builder::NonEmptyStringValueParser::new().map(ProviderMailboxId))]
        mailbox: ProviderMailboxId,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// Run one `mail` subcommand.
pub async fn run(command: MailCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let command = match command {
        MailCommandLine::List => MailCommand::List {},
        MailCommandLine::Release { agent, yes } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Delete {}'s mailbox and all its mail", agent.as_ref()),
                agent.as_ref(),
            )?;
            MailCommand::Release {
                confirm: agent.clone(),
                agent,
            }
        }
        MailCommandLine::DeleteOrphan {
            mailbox: ProviderMailboxId(mailbox),
            yes,
        } => {
            let confirm = confirm::confirmed(
                context.env,
                yes,
                &format!("Delete mailbox {mailbox} and all its mail at the provider"),
                &mailbox,
            )?;
            MailCommand::DeleteOrphan { mailbox, confirm }
        }
    };
    match control_plane.run(&AdminCommand::Mail(command)).await? {
        AdminOutcome::Mail(outcome) => context.print(&outcome, human),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

/// What an outcome prints.
fn human(outcome: &MailOutcome) -> String {
    match outcome {
        MailOutcome::Mailboxes {
            environment,
            mailboxes,
        } => listing(environment, mailboxes).join("\n"),
        MailOutcome::NothingToRelease => {
            "this environment has no mailbox for that agent: nothing to release".to_owned()
        }
        MailOutcome::Released { mailbox } => format!("released {mailbox}"),
        MailOutcome::Deleted { mailbox } => format!("deleted {mailbox}"),
    }
}

/// One listing line per mailbox, then the counts.
fn listing(environment: &str, mailboxes: &[MailboxView]) -> Vec<String> {
    let mut lines = vec![format!("environment: {environment}")];
    for view in mailboxes {
        let whose = match &view.ownership {
            MailboxOwnership::ThisEnvironment { agent } => agent.as_ref().to_owned(),
            MailboxOwnership::OtherEnvironment { environment } => format!("({environment})"),
            MailboxOwnership::Orphan | MailboxOwnership::Recording | MailboxOwnership::Untagged => {
                "-".to_owned()
            }
        };
        let newest = match &view.newest_mail {
            NewestMail::None => "none".to_owned(),
            NewestMail::At { at } => at.to_rfc3339(),
            NewestMail::Unknown => "unknown".to_owned(),
        };
        lines.push(format!(
            "{}  {:<9}  {}  created={}  messages={}  newest={}",
            view.id,
            view.ownership.label(),
            whose,
            view.created_at
                .map_or_else(|| "unknown".to_owned(), |at| at.to_rfc3339()),
            view.message_count
                .map_or_else(|| "unknown".to_owned(), |count| count.to_string()),
            newest,
        ));
    }
    let count = |label: &str| {
        mailboxes
            .iter()
            .filter(|view| view.ownership.label() == label)
            .count()
    };
    lines.push(format!(
        "total {}: this-env {}, other-env {}, orphan {}, recording {}, untagged {}",
        mailboxes.len(),
        count("this-env"),
        count("other-env"),
        count("orphan"),
        count("recording"),
        count("untagged"),
    ));
    lines
}
