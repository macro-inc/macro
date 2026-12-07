#![deny(missing_docs)]
//! A stand-in for the email service's internal gRPC API, for the suggestions
//! bench (`crates/ai/suggestions/suggestion_generation/bench`). Seeded mail
//! never reaches Gmail or Outlook, so `RecentMail` answers from the persona
//! files the bench writes; every other call, and a recent read for a person
//! with no file, goes to the real email service.

#[cfg(test)]
mod test;

use std::path::PathBuf;

use email_service_rpc::api::{
    DraftAheadOutcome, ExistingMailbox, InboxWindow, IndexCursor, IndexPage, IndexedMessage,
    MacroUserIdStr, MailCommand, MailOutcome, MessageList, MessagePage, OverseenMessage,
    RecentInboxMessagesResponse, RecentMailFolder, RecentRead,
};
use email_service_rpc::client::EmailRpcClient;
use email_service_rpc::{
    AgentMailboxes, CallError, DraftReplies, EmailRpcError, ErrorCode, ErrorResponse, MailAdmin,
    RecentMail,
};
use macro_rpc::error::RpcError;
use uuid::Uuid;

/// The one window read of each folder the stand-in serves, as the bench's
/// `personas.ts` writes it (`reads.json` in the mailbox directory).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub struct ServedReads {
    /// The inbox's month read, answered from `window/{email}.json`.
    pub month: WindowShape,
    /// The sent folder's read, answered from `sent/{email}.json`.
    pub sent: WindowShape,
}

/// A window read without its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub struct WindowShape {
    /// Days back.
    pub days: u16,
    /// Most messages.
    pub limit: u16,
    /// How many of the newest carry text.
    pub texts: u16,
    /// The text's length.
    pub snippet_chars: u16,
}

impl WindowShape {
    fn matches(self, window: &InboxWindow) -> bool {
        self.days == window.days
            && self.limit == window.limit
            && self.texts == window.texts
            && self.snippet_chars == window.snippet_chars
    }
}

impl std::fmt::Display for WindowShape {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "days={} limit={} texts={} snippet_chars={}",
            self.days, self.limit, self.texts, self.snippet_chars
        )
    }
}

/// Which of a person's persona files exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaFiles {
    /// `inbox/{email}.json`: their newest mail.
    pub newest: bool,
    /// `window/{email}.json`: their month of inbox mail.
    pub month: bool,
    /// `sent/{email}.json`: their month of sent mail.
    pub sent: bool,
}

/// How the stand-in answers one recent read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// From `inbox/{email}.json`.
    Newest,
    /// From `window/{email}.json`.
    Month,
    /// From `sent/{email}.json`.
    Sent,
    /// Refused with `InvalidRequest` and this message: the person's files
    /// hold one month, so any other window would be answered wrong.
    Refuse(String),
    /// From the real email service.
    Forward,
}

/// How to answer `read` for a person with `files`. A person with a month
/// file gets exactly the month read and the sent read answered from files
/// and every other window refused; a person without one goes to the real
/// service, as does a newest read for a person with no newest file.
pub fn route(read: RecentRead, files: PersonaFiles, reads: &ServedReads) -> Route {
    let window = match read {
        RecentRead::Newest { .. } if files.newest => return Route::Newest,
        RecentRead::Newest { .. } => return Route::Forward,
        RecentRead::Window(window) => window,
    };

    // A sent read is served only when it is exactly the bench's sent read
    // and the person has a sent file; an inbox read only when it is exactly
    // the month read. Anything else for a person with a month is refused.
    match window.folder {
        RecentMailFolder::Sent if files.sent && reads.sent.matches(&window) => Route::Sent,
        RecentMailFolder::Inbox if files.month && reads.month.matches(&window) => Route::Month,
        RecentMailFolder::Sent if files.month => Route::Refuse(format!(
            "the bench's stand-in serves only the sent read {}",
            reads.sent
        )),
        RecentMailFolder::Inbox if files.month => Route::Refuse(format!(
            "the bench's stand-in serves only the month read {}",
            reads.month
        )),
        RecentMailFolder::Sent | RecentMailFolder::Inbox => Route::Forward,
    }
}

/// `RecentMail` from persona files, falling back to the real service.
pub struct PersonaMail {
    /// Holds `inbox/`, `window/` and `sent/`, each `{email}.json`.
    pub directory: PathBuf,
    /// The window reads the files answer.
    pub reads: ServedReads,
    /// The real email service.
    pub upstream: Upstream,
}

impl PersonaMail {
    fn file(&self, folder: &str, email: &str) -> PathBuf {
        self.directory.join(folder).join(format!("{email}.json"))
    }

    async fn read(&self, path: PathBuf) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
        let bytes = tokio::fs::read(&path).await.map_err(|error| {
            ErrorResponse::new(
                ErrorCode::Internal,
                format!("a persona file is unreadable: {}", error.kind()),
            )
        })?;
        parse_persona_file(&bytes)
    }
}

/// A persona file: the REST shape of [`RecentInboxMessagesResponse`].
pub fn parse_persona_file(bytes: &[u8]) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
    serde_json::from_slice(bytes).map_err(|error| {
        // The error's category and place, never its text, which can quote mail.
        ErrorResponse::new(
            ErrorCode::Internal,
            format!(
                "a persona file does not parse: {:?} at line {} column {}",
                error.classify(),
                error.line(),
                error.column()
            ),
        )
    })
}

impl RecentMail for PersonaMail {
    type Error = ErrorResponse;

    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
        let email = user.email_str().to_owned();
        let newest = self.file("inbox", &email);
        let month = self.file("window", &email);
        let sent = self.file("sent", &email);
        let files = PersonaFiles {
            newest: tokio::fs::try_exists(&newest).await.unwrap_or(false),
            month: tokio::fs::try_exists(&month).await.unwrap_or(false),
            sent: tokio::fs::try_exists(&sent).await.unwrap_or(false),
        };
        match route(read, files, &self.reads) {
            Route::Newest => self.read(newest).await,
            Route::Month => self.read(month).await,
            Route::Sent => self.read(sent).await,
            Route::Refuse(message) => Err(ErrorResponse::new(ErrorCode::InvalidRequest, message)),
            Route::Forward => self.upstream.recent_messages(user, read).await,
        }
    }
}

/// The real email service, called as a service each RPC's policy allows
/// (`email_service_rpc::caller`): the harness for recent mail, mailbox
/// reads and `mail`, the authentication service for provisioning and
/// release, the email service for drafts. Its errors keep their code and
/// message; an unreachable service answers `Unavailable`.
pub struct Upstream {
    /// Calls as `agent-harness-service`.
    pub as_harness: EmailRpcClient,
    /// Calls as `authentication-service`.
    pub as_authentication: EmailRpcClient,
    /// Calls as `email-service`.
    pub as_email: EmailRpcClient,
}

/// `error` as the stand-in answers it.
fn forwarded(error: EmailRpcError) -> ErrorResponse {
    if let Some(code) = CallError::code(&error) {
        let message = CallError::message(&error).unwrap_or_default();
        return ErrorResponse::new(code, message);
    }
    let code = match error {
        RpcError::DeadlineExceeded | RpcError::Unavailable(_) => ErrorCode::Unavailable,
        RpcError::Service { .. } | RpcError::Status { .. } | RpcError::InvalidAnswer(_) => {
            ErrorCode::Internal
        }
    };
    ErrorResponse::new(code, format!("the email service failed: {error}"))
}

impl RecentMail for Upstream {
    type Error = ErrorResponse;

    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
        self.as_harness
            .recent_messages(user, read)
            .await
            .map_err(forwarded)
    }
}

impl AgentMailboxes for Upstream {
    type Error = ErrorResponse;

    async fn mailbox(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<ExistingMailbox, ErrorResponse> {
        self.as_harness.mailbox(agent).await.map_err(forwarded)
    }

    async fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: MessagePage,
    ) -> Result<MessageList, ErrorResponse> {
        self.as_harness
            .messages(agent, page)
            .await
            .map_err(forwarded)
    }

    async fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<OverseenMessage, ErrorResponse> {
        self.as_harness
            .message(agent, message_id)
            .await
            .map_err(forwarded)
    }

    async fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<IndexCursor>,
    ) -> Result<IndexPage, ErrorResponse> {
        self.as_harness
            .indexed_messages(agent, after)
            .await
            .map_err(forwarded)
    }

    async fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<IndexedMessage, ErrorResponse> {
        self.as_harness
            .indexed_message(agent, message_id)
            .await
            .map_err(forwarded)
    }

    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.as_authentication
            .provision(agent)
            .await
            .map_err(forwarded)
    }

    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.as_authentication
            .release(agent)
            .await
            .map_err(forwarded)
    }
}

impl MailAdmin for Upstream {
    type Error = ErrorResponse;

    async fn run(&self, command: MailCommand) -> Result<MailOutcome, ErrorResponse> {
        self.as_harness.run(command).await.map_err(forwarded)
    }
}

impl DraftReplies for Upstream {
    type Error = ErrorResponse;

    async fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<DraftAheadOutcome, ErrorResponse> {
        self.as_email
            .draft_ahead(owner, thread_id)
            .await
            .map_err(forwarded)
    }
}
