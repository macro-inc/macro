//! `teammates_admin mail`: agent teammates' mailboxes at the mail provider,
//! whose one account serves every environment, as the control plane's
//! `mail` commands (`POST /internal/admin`, with the operator key). The
//! harness forwards them to email_service, which holds the provider key.
//! Prints ids, times and counts only, never mail.

use std::time::Duration;

use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use teammates_control::domain::areas::mail::{
    MailCommand, MailOutcome, MailboxOwnership, MailboxView, NewestMail,
};
use teammates_control::domain::{AdminCommand, AdminOutcome};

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
        #[arg(value_parser = agent_id)]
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
        mailbox: String,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

fn agent_id(text: &str) -> Result<MacroUserIdStr<'static>, String> {
    MacroUserIdStr::parse_from_str(text)
        .map(CowLike::into_owned)
        .map_err(|_| "not an agent user id: macro|<email>".to_owned())
}

/// Run one `mail` subcommand.
pub async fn run(command: MailCommandLine) -> Result<(), rootcause::Report> {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    match command {
        MailCommandLine::List => match mail(&control_plane, MailCommand::List {}).await? {
            MailOutcome::Mailboxes {
                environment,
                mailboxes,
            } => print_listing(&environment, &mailboxes),
            other => return Err(unexpected(&other)),
        },
        MailCommandLine::Release { agent, yes } => {
            let confirm = if yes {
                agent.clone()
            } else {
                let typed = confirm::answer(
                    &format!("Delete {}'s mailbox and all its mail", agent.as_ref()),
                    agent.as_ref(),
                )?;
                agent_id(&typed)
                    .map_err(|_| rootcause::report!("not confirmed: nothing changed"))?
            };
            match mail(&control_plane, MailCommand::Release { agent, confirm }).await? {
                MailOutcome::NothingToRelease => {
                    println!("this environment has no mailbox for that agent: nothing to release");
                }
                MailOutcome::Released { mailbox } => println!("released {mailbox}"),
                other => return Err(unexpected(&other)),
            }
        }
        MailCommandLine::DeleteOrphan { mailbox, yes } => {
            let confirm = if yes {
                mailbox.clone()
            } else {
                confirm::answer(
                    &format!("Delete mailbox {mailbox} and all its mail at the provider"),
                    &mailbox,
                )?
            };
            match mail(
                &control_plane,
                MailCommand::DeleteOrphan { mailbox, confirm },
            )
            .await?
            {
                MailOutcome::Deleted { mailbox } => println!("deleted {mailbox}"),
                other => return Err(unexpected(&other)),
            }
        }
    }
    Ok(())
}

async fn mail(
    control_plane: &ControlPlane,
    command: MailCommand,
) -> Result<MailOutcome, rootcause::Report> {
    match control_plane.run(&AdminCommand::Mail(command)).await? {
        AdminOutcome::Mail(outcome) => Ok(outcome),
        other => Err(rootcause::report!(
            "the harness answered another area's outcome: {other:?}"
        )),
    }
}

fn unexpected(outcome: &MailOutcome) -> rootcause::Report {
    rootcause::report!("the harness answered another command's outcome: {outcome:?}")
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

fn print_listing(environment: &str, mailboxes: &[MailboxView]) {
    for line in listing(environment, mailboxes) {
        println!("{line}");
    }
}
