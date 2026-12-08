//! The gRPC client: [`EmailRpcClient`] implements [`RecentMail`],
//! [`AgentMailboxes`], [`MailAdmin`] and [`DraftReplies`] over the email
//! service's gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call
//! carries a deadline, zstd compression, the caller's trace context and a
//! `rpc.client` span (`macro_rpc::client`). Reads and `Release` are retried
//! while the service cannot be reached; `Provision`, `MailAdmin.Run` and
//! `DraftReplies.DraftAhead` are sent once.

use std::time::Duration;

use macro_rpc::client::{
    ConnectError, Credentials, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
use macro_rpc::convert::required;
use macro_rpc::tls::InternalRpcCredentials;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::api::{
    DraftAheadOutcome, ExistingMailbox, IndexCursor, IndexPage, IndexedMessage, MacroUserIdStr,
    MailCommand, MailOutcome, MessageList, MessagePage, OverseenMessage,
    RecentInboxMessagesResponse, RecentRead,
};
use crate::convert;
use crate::errors::EmailRpcError;
use crate::generated as proto;
use crate::generated::agent_mailboxes_client::AgentMailboxesClient;
use crate::generated::draft_replies_client::DraftRepliesClient;
use crate::generated::mail_admin_client::MailAdminClient;
use crate::generated::recent_mail_client::RecentMailClient;
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{AgentMailboxes, DraftReplies, MailAdmin, RecentMail};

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

const RECENT_MAIL: &str = proto::recent_mail_server::SERVICE_NAME;
const AGENT_MAILBOXES: &str = proto::agent_mailboxes_server::SERVICE_NAME;
const MAIL_ADMIN: &str = proto::mail_admin_server::SERVICE_NAME;
const DRAFT_REPLIES: &str = proto::draft_replies_server::SERVICE_NAME;

/// The email service's internal API over gRPC.
#[derive(Clone)]
pub struct EmailRpcClient {
    recent: RecentMailClient<TracedChannel>,
    mailboxes: AgentMailboxesClient<TracedChannel>,
    admin: MailAdminClient<TracedChannel>,
    drafts: DraftRepliesClient<TracedChannel>,
}

impl std::fmt::Debug for EmailRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmailRpcClient")
            .finish_non_exhaustive()
    }
}

/// `$client`, a generated client, with the message limits and the
/// compression both sides use.
macro_rules! configured {
    ($client:expr) => {{
        let mut client = $client
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            client = client.accept_compressed(encoding);
        }
        client
    }};
}

impl EmailRpcClient {
    /// A client of the email service at `url` (its `EmailServiceRpcUrl`),
    /// which must present a certificate of the CA naming `server_identity`
    /// (its `EmailServiceRpcIdentity`), presenting `credentials`. Makes no
    /// request.
    pub fn connect(
        url: &impl std::fmt::Display,
        server_identity: &impl std::fmt::Display,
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
            recent: configured!(RecentMailClient::new(channel.clone())),
            mailboxes: configured!(AgentMailboxesClient::new(channel.clone())),
            admin: configured!(MailAdminClient::new(channel.clone())),
            drafts: configured!(DraftRepliesClient::new(channel)),
        }
    }
}

fn method(service: &'static str, method: &'static str) -> Method {
    Method { service, method }
}

impl RecentMail for EmailRpcClient {
    type Error = EmailRpcError;

    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, EmailRpcError> {
        let answer = unary(
            method(RECENT_MAIL, "ListRecentMessages"),
            Idempotency::Idempotent,
            RECENT_MAIL_TIMEOUT,
            convert::recent_messages_request(&user, read),
            |request| {
                let mut client = self.recent.clone();
                async move { client.list_recent_messages(request).await }
            },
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
        let answer = unary(
            method(AGENT_MAILBOXES, "GetMailbox"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::agent_request(&agent),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.get_mailbox(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: MessagePage,
    ) -> Result<MessageList, EmailRpcError> {
        let answer = unary(
            method(AGENT_MAILBOXES, "ListMessages"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::list_messages_request(&agent, page),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.list_messages(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<OverseenMessage, EmailRpcError> {
        let answer = unary(
            method(AGENT_MAILBOXES, "GetMessage"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::message_request(&agent, message_id),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.get_message(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<IndexCursor>,
    ) -> Result<IndexPage, EmailRpcError> {
        let answer = unary(
            method(AGENT_MAILBOXES, "ListIndexed"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::list_indexed_request(&agent, after),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.list_indexed(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }

    async fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<IndexedMessage, EmailRpcError> {
        let answer = unary(
            method(AGENT_MAILBOXES, "GetIndexed"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::message_request(&agent, message_id),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.get_indexed(request).await }
            },
        )
        .await?;
        Ok(required(answer.message, "message")?.try_into()?)
    }

    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), EmailRpcError> {
        unary(
            method(AGENT_MAILBOXES, "Provision"),
            // Retrying after a lost reply would increment failure backoff
            // attempts; the background reconciler retries failures instead.
            Idempotency::Once,
            MAILBOX_TIMEOUT,
            convert::agent_request(&agent),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.provision(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), EmailRpcError> {
        unary(
            method(AGENT_MAILBOXES, "Release"),
            Idempotency::Idempotent,
            MAILBOX_TIMEOUT,
            convert::agent_request(&agent),
            |request| {
                let mut client = self.mailboxes.clone();
                async move { client.release(request).await }
            },
        )
        .await?;
        Ok(())
    }
}

impl MailAdmin for EmailRpcClient {
    type Error = EmailRpcError;

    async fn run(&self, command: MailCommand) -> Result<MailOutcome, EmailRpcError> {
        let answer = unary(
            method(MAIL_ADMIN, "Run"),
            // A command deletes mailboxes: never sent twice.
            Idempotency::Once,
            MAIL_ADMIN_TIMEOUT,
            proto::RunMailCommandRequest::from(command),
            |request| {
                let mut client = self.admin.clone();
                async move { client.run(request).await }
            },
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
        let answer = unary(
            method(DRAFT_REPLIES, "DraftAhead"),
            // Each attempt may spend a model call and a slot of the daily
            // cap: never sent twice.
            Idempotency::Once,
            DRAFT_AHEAD_TIMEOUT,
            convert::draft_ahead_request(&owner, thread_id),
            |request| {
                let mut client = self.drafts.clone();
                async move { client.draft_ahead(request).await }
            },
        )
        .await?;
        Ok(answer.try_into()?)
    }
}
