//! The operator's `mail` commands (`teammates_admin mail`, through the
//! teammates control plane) over the provider account's mailboxes. One
//! account serves every environment, so each mailbox is placed by
//! this environment's database and the owner tag the making environment put
//! on it: this environment's, another environment's, an orphan (tagged as
//! this environment's, in no row of its database), or untagged (made before
//! mailboxes were tagged; no environment can tell whose). Only an orphan is
//! ever deleted here. Ids, times and counts only; never mail content.

mod commands;
/// Fakes shared with agent_mailbox_inbound's tests.
#[cfg(any(test, feature = "test-utils"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
#[doc(hidden)]
pub mod test;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;

use crate::models::{AgentMailboxError, MessagePage, ProviderMailbox, ProviderMailboxId};
use crate::ports::{
    AgentDirectory, AgentMailboxRepository, MailChanges, MailProvider, MailboxInventory,
    ProviderError, TeammatesRollout,
};
use crate::service::AgentMailboxService;

pub use commands::{
    MAIL_ADMIN_PATH, MailAdminRefusal, MailCommand, MailCommandKind, MailOutcome, MailboxOwnership,
    MailboxView, NewestMail,
};

/// Whose a provider mailbox is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ownership {
    /// This environment's database records it, for this agent.
    Recorded(MacroUserIdStr<'static>),
    /// Another environment made it.
    OtherEnvironment(String),
    /// This environment made it over [`ORPHAN_MIN_AGE`] ago and no row
    /// records it: safe to delete.
    Orphan,
    /// This environment made it moments ago and no row records it yet: a
    /// create may still be recording it.
    Recording,
    /// Made before mailboxes were tagged and not in this database: it may be
    /// another environment's.
    Untagged,
}

impl Ownership {
    /// Its name in a listing.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Recorded(_) => "this-env",
            Self::OtherEnvironment(_) => "other-env",
            Self::Orphan => "orphan",
            Self::Recording => "recording",
            Self::Untagged => "untagged",
        }
    }
}

/// One provider mailbox as an operator sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxReport {
    /// The mailbox.
    pub mailbox: ProviderMailbox,
    /// Whose it is.
    pub ownership: Ownership,
    /// When its newest message arrived or went out; `None` when it holds
    /// none, or reading it failed (`newest_unknown`).
    pub newest_mail: Option<DateTime<Utc>>,
    /// Reading its newest message failed.
    pub newest_unknown: bool,
}

/// Why an operator command was not done. Messages name mailbox ids, never
/// an agent's user id (it carries an email).
#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum MailboxAdminError {
    /// The provider failed.
    #[error("the mail provider failed: {0}")]
    Provider(#[source] ProviderError),
    /// The mailbox is not an orphan of this environment, so it is left alone.
    #[error("{id} is {label}, not an orphan of this environment: not deleted")]
    NotAnOrphan {
        /// The mailbox.
        id: String,
        /// Whose it is.
        label: String,
    },
    /// The provider account holds no such mailbox.
    #[error("the provider has no mailbox {0}")]
    NoSuchMailbox(String),
    /// The id the operator typed is not the one the command acts on.
    #[error("not confirmed: nothing changed")]
    Unconfirmed,
    /// The agent is still seated: the reconciler would make its mailbox
    /// again.
    #[error("the agent is still a seated agent teammate: remove the agent instead")]
    StillSeated,
    /// The mailbox service failed.
    #[error("the mailbox service failed: {0}")]
    Mailboxes(#[source] AgentMailboxError),
}

/// This environment's agent mailboxes, as the operator's commands read and
/// release them.
pub trait AgentMailboxRecords: Send + Sync + 'static {
    /// Every provider mailbox this environment records, with its agent.
    fn recorded(
        &self,
    ) -> impl Future<
        Output = Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, AgentMailboxError>,
    > + Send;
    /// Whether `agent` is a seated agent teammate.
    fn seated(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, AgentMailboxError>> + Send;
    /// Delete `agent`'s mailbox and its mail, as removing the agent does.
    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send;
}

impl<Repository, Provider, Directory, Rollout, Changes> AgentMailboxRecords
    for AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    fn recorded(
        &self,
    ) -> impl Future<
        Output = Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, AgentMailboxError>,
    > + Send {
        AgentMailboxService::recorded_mailboxes(self)
    }

    fn seated(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, AgentMailboxError>> + Send {
        AgentMailboxService::seated(self, agent)
    }

    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send {
        AgentMailboxService::release(self, agent)
    }
}

impl<Records: AgentMailboxRecords> AgentMailboxRecords for Arc<Records> {
    fn recorded(
        &self,
    ) -> impl Future<
        Output = Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, AgentMailboxError>,
    > + Send {
        Records::recorded(self)
    }

    fn seated(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, AgentMailboxError>> + Send {
        Records::seated(self, agent)
    }

    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send {
        Records::release(self, agent)
    }
}

/// The operator use cases over this environment's mailboxes and the
/// provider account.
pub struct MailboxAdmin<Records, Provider> {
    records: Records,
    provider: Provider,
    environment: String,
}

impl<Records, Provider> MailboxAdmin<Records, Provider>
where
    Records: AgentMailboxRecords,
    Provider: MailProvider + MailboxInventory,
{
    /// Compose it for `environment` (the owner tag's environment name).
    pub fn new(records: Records, provider: Provider, environment: String) -> Self {
        Self {
            records,
            provider,
            environment,
        }
    }

    /// Run one `mail` command, in its `agent_mailbox.admin` span. A
    /// destructive one goes ahead only when its `confirm` is the id it acts
    /// on.
    pub async fn run(&self, command: MailCommand) -> Result<MailOutcome, MailboxAdminError> {
        let kind: &'static str = command.kind().into();
        let target = command.target();
        let span = tracing::info_span!(
            "agent_mailbox.admin",
            command = kind,
            target = target.as_deref(),
            outcome = tracing::field::Empty,
        );
        let ran = async {
            match command {
                MailCommand::List {} => Ok(MailOutcome::Mailboxes {
                    environment: self.environment.clone(),
                    mailboxes: self.list().await?.into_iter().map(view).collect(),
                }),
                MailCommand::Release { agent, confirm } => {
                    if confirm != agent {
                        return Err(MailboxAdminError::Unconfirmed);
                    }
                    self.release(&agent).await
                }
                MailCommand::DeleteOrphan { mailbox, confirm } => {
                    if confirm != mailbox {
                        return Err(MailboxAdminError::Unconfirmed);
                    }
                    let mailbox = ProviderMailboxId(mailbox);
                    self.delete_orphan(&mailbox).await?;
                    Ok(MailOutcome::Deleted { mailbox: mailbox.0 })
                }
            }
        }
        .instrument(span.clone())
        .await;
        match &ran {
            Ok(_) => span.record("outcome", "ok"),
            Err(error) => {
                let kind: &'static str = error.into();
                span.record("outcome", kind)
            }
        };
        ran
    }

    /// Release a removed agent's mailbox: refused while the agent is seated,
    /// as the reconciler would make it again.
    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<MailOutcome, MailboxAdminError> {
        let Some(mailbox) = self.recorded(agent).await? else {
            return Ok(MailOutcome::NothingToRelease);
        };
        if self
            .records
            .seated(agent)
            .await
            .map_err(MailboxAdminError::Mailboxes)?
        {
            return Err(MailboxAdminError::StillSeated);
        }
        self.records
            .release(agent)
            .await
            .map_err(MailboxAdminError::Mailboxes)?;
        Ok(MailOutcome::Released { mailbox: mailbox.0 })
    }

    /// Every mailbox the provider account holds, placed.
    #[tracing::instrument(name = "agent_mailbox.admin.list", skip_all, err)]
    pub async fn list(&self) -> Result<Vec<MailboxReport>, MailboxAdminError> {
        let recorded = self.recorded_mailboxes().await?;
        let mailboxes = self
            .provider
            .mailboxes()
            .await
            .map_err(MailboxAdminError::Provider)?;
        let mut reports = Vec::with_capacity(mailboxes.len());
        for mailbox in mailboxes {
            let ownership = self.place(&mailbox, &recorded);
            let newest = self
                .provider
                .list_messages(
                    &mailbox.id,
                    &MessagePage {
                        cursor: None,
                        limit: Some(1),
                    },
                )
                .await;
            let (newest_mail, newest_unknown) = match newest {
                Ok(list) => (
                    list.messages.first().and_then(|message| message.created_at),
                    false,
                ),
                Err(_) => (None, true),
            };
            reports.push(MailboxReport {
                mailbox,
                ownership,
                newest_mail,
                newest_unknown,
            });
        }
        Ok(reports)
    }

    /// The provider mailbox this environment records for `agent`, if any.
    pub async fn recorded(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProviderMailboxId>, MailboxAdminError> {
        let recorded = self.recorded_mailboxes().await?;
        Ok(recorded
            .into_iter()
            .find(|(_, recorded)| recorded.as_ref() == agent.as_ref())
            .map(|(id, _)| id))
    }

    /// Delete a mailbox only when it is an orphan of this environment: made
    /// by it, recorded by no row of its database.
    #[tracing::instrument(name = "agent_mailbox.admin.delete_orphan", skip_all, err)]
    pub async fn delete_orphan(&self, id: &ProviderMailboxId) -> Result<(), MailboxAdminError> {
        let recorded = self.recorded_mailboxes().await?;
        let mailbox = self
            .provider
            .mailboxes()
            .await
            .map_err(MailboxAdminError::Provider)?
            .into_iter()
            .find(|mailbox| &mailbox.id == id)
            .ok_or_else(|| MailboxAdminError::NoSuchMailbox(id.0.clone()))?;
        let ownership = self.place(&mailbox, &recorded);
        if ownership != Ownership::Orphan {
            return Err(MailboxAdminError::NotAnOrphan {
                id: id.0.clone(),
                label: ownership.label().to_owned(),
            });
        }
        self.provider
            .delete_mailbox(id)
            .await
            .map_err(MailboxAdminError::Provider)
    }

    async fn recorded_mailboxes(
        &self,
    ) -> Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, MailboxAdminError> {
        self.records
            .recorded()
            .await
            .map_err(MailboxAdminError::Mailboxes)
    }

    fn place(
        &self,
        mailbox: &ProviderMailbox,
        recorded: &[(ProviderMailboxId, MacroUserIdStr<'static>)],
    ) -> Ownership {
        place(mailbox, recorded, &self.environment, Utc::now())
    }
}

/// Whose `mailbox` is, for this `environment` with the `recorded` rows. A
/// mailbox of this environment younger than [`ORPHAN_MIN_AGE`] may be a
/// create not recorded yet, so it is never an orphan.
fn place(
    mailbox: &ProviderMailbox,
    recorded: &[(ProviderMailboxId, MacroUserIdStr<'static>)],
    environment: &str,
    now: DateTime<Utc>,
) -> Ownership {
    if let Some((_, agent)) = recorded.iter().find(|(id, _)| id == &mailbox.id) {
        return Ownership::Recorded(agent.clone());
    }
    let settled = mailbox
        .created_at
        .is_some_and(|created_at| now - created_at >= ORPHAN_MIN_AGE);
    match &mailbox.owner {
        Some(owner) if owner == environment && settled => Ownership::Orphan,
        Some(owner) if owner == environment => Ownership::Recording,
        Some(owner) => Ownership::OtherEnvironment(owner.clone()),
        None => Ownership::Untagged,
    }
}

/// A report as the operator's listing shows it.
fn view(report: MailboxReport) -> MailboxView {
    MailboxView {
        id: report.mailbox.id.0,
        ownership: match report.ownership {
            Ownership::Recorded(agent) => MailboxOwnership::ThisEnvironment { agent },
            Ownership::OtherEnvironment(environment) => {
                MailboxOwnership::OtherEnvironment { environment }
            }
            Ownership::Orphan => MailboxOwnership::Orphan,
            Ownership::Recording => MailboxOwnership::Recording,
            Ownership::Untagged => MailboxOwnership::Untagged,
        },
        created_at: report.mailbox.created_at,
        message_count: report.mailbox.message_count,
        newest_mail: match (report.newest_mail, report.newest_unknown) {
            (_, true) => NewestMail::Unknown,
            (Some(at), false) => NewestMail::At { at },
            (None, false) => NewestMail::None,
        },
    }
}

/// How old a mailbox of this environment with no row must be to count as an
/// orphan: longer than any create takes to be recorded.
pub const ORPHAN_MIN_AGE: chrono::Duration = chrono::Duration::minutes(10);
