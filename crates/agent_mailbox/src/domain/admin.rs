//! Operator views of the provider account's mailboxes, for `teammates_admin
//! mail`. One account serves every environment, so each mailbox is placed by
//! this environment's database and the owner tag the making environment put
//! on it: this environment's, another environment's, an orphan (tagged as
//! this environment's, in no row of its database), or untagged (made before
//! mailboxes were tagged; no environment can tell whose). Only an orphan is
//! ever deleted here. Ids, times and counts only; never mail content.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::models::{MessagePage, ProviderMailbox, ProviderMailboxId};
use crate::domain::ports::{AgentMailboxRepository, MailProvider, MailboxInventory, ProviderError};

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

/// Why an operator action failed.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    /// The provider failed.
    #[error("the mail provider failed: {0}")]
    Provider(#[source] ProviderError),
    /// The database failed.
    #[error("the database failed: {0}")]
    Database(rootcause::Report),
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
}

/// The operator use cases over this environment's database and the provider
/// account.
pub struct MailboxAdmin<Repository, Provider> {
    repository: Repository,
    provider: Provider,
    environment: String,
}

impl<Repository, Provider> MailboxAdmin<Repository, Provider>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider + MailboxInventory,
{
    /// Compose it for `environment` (the owner tag's environment name).
    pub fn new(repository: Repository, provider: Provider, environment: String) -> Self {
        Self {
            repository,
            provider,
            environment,
        }
    }

    /// Every mailbox the provider account holds, placed.
    #[tracing::instrument(name = "agent_mailbox.admin.list", skip_all, err)]
    pub async fn list(&self) -> Result<Vec<MailboxReport>, AdminError> {
        let recorded = self
            .repository
            .recorded_mailboxes()
            .await
            .map_err(|error| AdminError::Database(rootcause::Report::new(error).into_dynamic()))?;
        let mailboxes = self
            .provider
            .mailboxes()
            .await
            .map_err(AdminError::Provider)?;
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
    ) -> Result<Option<ProviderMailboxId>, AdminError> {
        let recorded = self
            .repository
            .recorded_mailboxes()
            .await
            .map_err(|error| AdminError::Database(rootcause::Report::new(error).into_dynamic()))?;
        Ok(recorded
            .into_iter()
            .find(|(_, recorded)| recorded.as_ref() == agent.as_ref())
            .map(|(id, _)| id))
    }

    /// Delete a mailbox only when it is an orphan of this environment: made
    /// by it, recorded by no row of its database.
    #[tracing::instrument(name = "agent_mailbox.admin.delete_orphan", skip_all, err)]
    pub async fn delete_orphan(&self, id: &ProviderMailboxId) -> Result<(), AdminError> {
        let recorded = self
            .repository
            .recorded_mailboxes()
            .await
            .map_err(|error| AdminError::Database(rootcause::Report::new(error).into_dynamic()))?;
        let mailbox = self
            .provider
            .mailboxes()
            .await
            .map_err(AdminError::Provider)?
            .into_iter()
            .find(|mailbox| &mailbox.id == id)
            .ok_or_else(|| AdminError::NoSuchMailbox(id.0.clone()))?;
        let ownership = self.place(&mailbox, &recorded);
        if ownership != Ownership::Orphan {
            return Err(AdminError::NotAnOrphan {
                id: id.0.clone(),
                label: ownership.label().to_owned(),
            });
        }
        self.provider
            .delete_mailbox(id)
            .await
            .map_err(AdminError::Provider)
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

/// How old a mailbox of this environment with no row must be to count as an
/// orphan: longer than any create takes to be recorded.
pub const ORPHAN_MIN_AGE: chrono::Duration = chrono::Duration::minutes(10);
