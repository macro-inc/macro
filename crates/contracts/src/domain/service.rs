//! The packet use cases: what a sender, a signer, and the worker may do.
//!
//! Every change follows one path: the store locks the packet, a lifecycle
//! transition decides its next state, the audit log is sealed, and the packet
//! is stored with the secrets and mail the change owes.

mod sender;
mod signing;
mod upkeep;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};
use rootcause::Report;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use utoipa::ToSchema;

use super::audit;
use super::models::{
    ContractDatabase, DatabaseId, DocumentId, DraftRecipient, Packet, PacketError, PacketId,
    SigningOrder,
};
use super::notices;
use super::ports::{Accounts, Clock, ContractsError, DocumentFiles, Mailer, PacketStore, Reach};
use super::views::ListedPacket;

pub use upkeep::UpkeepReport;

/// Packets a list returns at a time.
pub const PAGE_SIZE: u32 = 50;
/// Largest PDF a packet may hold.
pub const MAX_DOCUMENT_BYTES: usize = 25 * 1024 * 1024;

/// What a sender supplies to start a packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractNewPacket)]
pub struct NewPacket {
    /// The packet's title.
    pub title: String,
    /// The stored PDFs to sign, in order.
    pub documents: Vec<DocumentId>,
    /// Who it goes to.
    pub recipients: Vec<DraftRecipient>,
    /// Whether signers are invited together or one after another.
    pub signing_order: SigningOrder,
    /// The Contracts databases it lives in.
    pub database_ids: Vec<DatabaseId>,
    /// The company it concerns.
    #[serde(default)]
    pub company: Option<String>,
    /// Days it stays open for signing once sent. Thirty when left out.
    #[serde(default)]
    pub expiration_days: Option<u16>,
    /// Days between reminders. No reminders when left out.
    #[serde(default)]
    pub reminder_days: Option<u16>,
}

/// A page of packets, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketPage)]
pub struct PacketPage {
    /// The packets.
    pub packets: Vec<ListedPacket>,
    /// Pass this as `before` to read the next page; absent on the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<PacketId>,
}

/// The sender's packets that changed since they last looked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractPacketChanges)]
pub struct PacketChanges {
    /// The changed packets, oldest change first.
    pub packets: Vec<ListedPacket>,
    /// Pass this as `since` next time.
    pub as_of: DateTime<Utc>,
}

/// What the Contracts workspace opens with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractWorkspace)]
pub struct Workspace {
    /// The sender's databases, oldest first.
    pub databases: Vec<ContractDatabase>,
    /// The first page of their packets.
    #[serde(flatten)]
    pub page: PacketPage,
    /// Pass this as `since` to read what changes from now on.
    pub as_of: DateTime<Utc>,
}

/// The packet use cases over their ports.
pub struct ContractsService {
    store: Arc<dyn PacketStore>,
    files: Arc<dyn DocumentFiles>,
    mailer: Arc<dyn Mailer>,
    accounts: Arc<dyn Accounts>,
    clock: Arc<dyn Clock>,
    mail_queued: Notify,
}

impl ContractsService {
    /// A service over these adapters.
    pub fn new(
        store: Arc<dyn PacketStore>,
        files: Arc<dyn DocumentFiles>,
        mailer: Arc<dyn Mailer>,
        accounts: Arc<dyn Accounts>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            files,
            mailer,
            accounts,
            clock,
            mail_queued: Notify::new(),
        }
    }

    /// Resolves when a change in this process has queued mail, so the worker
    /// sends it without waiting for its next round.
    pub async fn mail_queued(&self) {
        self.mail_queued.notified().await;
    }

    /// Refuse a user Contracts is not enabled for, as if it did not exist.
    async fn admit(&self, user: &str) -> Result<(), ContractsError> {
        if self.accounts.enabled(user).await {
            Ok(())
        } else {
            Err(ContractsError::NotFound)
        }
    }

    /// Apply one lifecycle step to a stored packet.
    async fn transition<Step>(
        &self,
        reach: Reach,
        id: PacketId,
        step: Step,
    ) -> Result<Packet, ContractsError>
    where
        Step: FnOnce(&Packet, DateTime<Utc>) -> Result<Packet, ContractsError> + Send + 'static,
    {
        let now = self.clock.now();
        let queued_mail = Arc::new(AtomicBool::new(false));
        let queued = queued_mail.clone();
        let packet = self
            .store
            .change(
                reach,
                id,
                Box::new(move |current| {
                    let next = audit::seal_events(step(current, now)?);
                    let change = notices::change_owed(Some(current), next, now);
                    queued.store(!change.mail.is_empty(), Ordering::Relaxed);
                    Ok(change)
                }),
            )
            .await?;
        if queued_mail.load(Ordering::Relaxed) {
            self.mail_queued.notify_one();
        }
        Ok(packet)
    }
}

/// A refusal for input that breaks a limit.
fn invalid(reason: &'static str) -> ContractsError {
    ContractsError::Packet(PacketError::Invalid(reason))
}

/// A failure from an adapter.
fn internal(report: Report) -> ContractsError {
    ContractsError::Internal(report)
}

#[cfg(test)]
pub(crate) mod test;
