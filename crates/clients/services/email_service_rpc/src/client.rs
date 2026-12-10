//! The gRPC client: [`EmailRpcClient`] implements [`RecentMail`],
//! [`AgentMailboxes`], [`MailAdmin`] and [`DraftReplies`] over the email
//! service's gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call
//! carries a deadline, zstd compression, the caller's trace context and an
//! `rpc.client` span via the `macro_rpc_build`-generated `*RpcClient` stubs.
//! Reads and `Release` are retried while the service cannot be reached;
//! `Provision`, `MailAdmin.Run` and `DraftReplies.DraftAhead` are sent once.

use std::time::Duration;

use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use macro_rpc::convert::required;
use service_urls::{EmailServiceRpcIdentity, EmailServiceRpcUrl};
use tonic::transport::Channel;
use uuid::Uuid;

use crate::api::{
    DraftAheadOutcome, ExistingMailbox, IndexCursor, IndexPage, IndexedMessage, MacroUserIdStr,
    MailCommand, MailOutcome, MessageList, MessagePage, OverseenMessage,
    RecentInboxMessagesResponse, RecentRead,
};
use crate::convert;
use crate::errors::{EmailErrors, EmailRpcError};
use crate::generated as proto;
use crate::generated::{
    AgentMailboxesRpcClient, DraftRepliesRpcClient, MailAdminRpcClient, RecentMailRpcClient,
};
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{AgentMailboxes, DraftReplies, MailAdmin, RecentMail};

pub use macro_rpc::tls::InternalRpcCredentials;

/// How long an agent mailbox call takes at most.
const MAILBOX_TIMEOUT: Duration = Duration::from_secs(30);
/// Recent mail is read live from every one of the user's providers.
const RECENT_MAIL_TIMEOUT: Duration = Duration::from_secs(60);
/// A `mail` command may walk every mailbox of the provider account.
const MAIL_ADMIN_TIMEOUT: Duration = Duration::from_secs(120);
/// A draft is a model call.
const DRAFT_AHEAD_TIMEOUT: Duration = Duration::from_secs(45);
/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The email service's internal API over gRPC.
#[derive(Clone)]
pub struct EmailRpcClient {
    recent: RecentMailRpcClient,
    mailboxes: AgentMailboxesRpcClient,
    admin: MailAdminRpcClient,
    drafts: DraftRepliesRpcClient,
}

impl std::fmt::Debug for EmailRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmailRpcClient")
            .finish_non_exhaustive()
    }
}

impl EmailRpcClient {
    /// A client of the email service at `url`, which must present a
    /// certificate of the CA naming `server_identity`, presenting
    /// `credentials`. Makes no request.
    pub fn connect(
        url: &EmailServiceRpcUrl,
        server_identity: &EmailServiceRpcIdentity,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`, whose client certificate identifies this
    /// service. Makes no request: it connects on the first call and
    /// reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory
    /// one).
    pub fn over_channel(channel: Channel) -> Self {
        let channel = traced(channel);
        Self {
            recent: RecentMailRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            mailboxes: AgentMailboxesRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            admin: MailAdminRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            drafts: DraftRepliesRpcClient::new(channel, MAX_MESSAGE_BYTES),
        }
    }
}

impl RecentMail for EmailRpcClient {
    type Error = EmailRpcError;

    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, EmailRpcError> {
        let answer = self
            .recent
            .list_recent_messages::<EmailErrors>(
                Idempotency::Idempotent,
                RECENT_MAIL_TIMEOUT,
                convert::recent_messages_request(&user, read),
            )
            .await?;
        Ok(answer.try_into()?)
    }
}

impl AgentMailboxes for EmailRpcClient {
    type Error = EmailRpcError;

    async fn mailbox(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<ExistingMailbox, EmailRpcError> {
        let answer = self
            .mailboxes
            .get_mailbox::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::agent_request(&agent),
            )
            .await?;
        Ok(answer.try_into()?)
    }

    async fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: MessagePage,
    ) -> Result<MessageList, EmailRpcError> {
        let answer = self
            .mailboxes
            .list_messages::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::list_messages_request(&agent, page),
            )
            .await?;
        Ok(answer.try_into()?)
    }

    async fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<OverseenMessage, EmailRpcError> {
        let answer = self
            .mailboxes
            .get_message::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::message_request(&agent, message_id),
            )
            .await?;
        Ok(answer.try_into()?)
    }

    async fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<IndexCursor>,
    ) -> Result<IndexPage, EmailRpcError> {
        let answer = self
            .mailboxes
            .list_indexed::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::list_indexed_request(&agent, after),
            )
            .await?;
        Ok(answer.try_into()?)
    }

    async fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<IndexedMessage, EmailRpcError> {
        let answer = self
            .mailboxes
            .get_indexed::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::message_request(&agent, message_id),
            )
            .await?;
        Ok(required(answer.message, "message")?.try_into()?)
    }

    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), EmailRpcError> {
        // Creating a provider mailbox and recording a failed attempt are
        // side-effectful; retries happen in background reconciliation.
        self.mailboxes
            .provision::<EmailErrors>(
                Idempotency::Once,
                MAILBOX_TIMEOUT,
                convert::agent_request(&agent),
            )
            .await?;
        Ok(())
    }

    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), EmailRpcError> {
        self.mailboxes
            .release::<EmailErrors>(
                Idempotency::Idempotent,
                MAILBOX_TIMEOUT,
                convert::agent_request(&agent),
            )
            .await?;
        Ok(())
    }
}

impl MailAdmin for EmailRpcClient {
    type Error = EmailRpcError;

    async fn run(&self, command: MailCommand) -> Result<MailOutcome, EmailRpcError> {
        let answer = self
            .admin
            .run::<EmailErrors>(
                // A command deletes mailboxes: never sent twice.
                Idempotency::Once,
                MAIL_ADMIN_TIMEOUT,
                proto::RunMailCommandRequest::from(command),
            )
            .await?;
        Ok(answer.try_into()?)
    }
}

impl DraftReplies for EmailRpcClient {
    type Error = EmailRpcError;

    async fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<DraftAheadOutcome, EmailRpcError> {
        let answer = self
            .drafts
            .draft_ahead::<EmailErrors>(
                // Each attempt may spend a model call and a slot of the daily
                // cap: never sent twice.
                Idempotency::Once,
                DRAFT_AHEAD_TIMEOUT,
                convert::draft_ahead_request(&owner, thread_id),
            )
            .await?;
        Ok(answer.try_into()?)
    }
}
