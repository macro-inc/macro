//! The server side: [`add_services`] puts the email service's
//! [`RecentMail`], [`AgentMailboxes`], [`MailAdmin`] and [`DraftReplies`]
//! implementations on a `macro_rpc` server.
//!
//! Only a certificate of the internal CA gets a connection; the generated
//! `Authorized*` wrappers enforce [`crate::caller::policy`] before any
//! handler runs and answer a bare `PERMISSION_DENIED` (no domain
//! `ErrorInfo`) otherwise. Every message is converted (malformed input
//! answers `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidRequest`](crate::ErrorCode::InvalidRequest)), and
//! every [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::ServerBuilder;
use tonic::{Request, Response, Status};

use crate::caller;
use crate::convert;
use crate::errors::{EmailErrors, ErrorResponse};
use crate::generated as proto;
use crate::generated::{
    AuthorizedAgentMailboxes, AuthorizedDraftReplies, AuthorizedMailAdmin, AuthorizedRecentMail,
};
use crate::service::{AgentMailboxes, DraftReplies, MailAdmin, RecentMail};

/// Largest message either side encodes or decodes: a window of recent mail
/// (500 messages with snippets) or one message with its HTML.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Serve `recent`, `mailboxes`, `admin` and `drafts` on `server` (with the
/// proto's descriptors, for reflection).
pub fn add_services<Recent, Mailboxes, Admin, Drafts>(
    server: ServerBuilder,
    recent: Arc<Recent>,
    mailboxes: Arc<Mailboxes>,
    admin: Arc<Admin>,
    drafts: Arc<Drafts>,
) -> ServerBuilder
where
    Recent: RecentMail<Error = ErrorResponse>,
    Mailboxes: AgentMailboxes<Error = ErrorResponse>,
    Admin: MailAdmin<Error = ErrorResponse>,
    Drafts: DraftReplies<Error = ErrorResponse>,
{
    let policy = caller::policy();
    server
        .add_service(
            AuthorizedRecentMail::new(Adapter { inner: recent }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedAgentMailboxes::new(Adapter { inner: mailboxes }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedMailAdmin::new(Adapter { inner: admin }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedDraftReplies::new(Adapter { inner: drafts }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<EmailErrors>(error.code, error.message)
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<EmailErrors>(&error)
}

/// A generated server's adapter to one trait.
struct Adapter<Inner> {
    inner: Arc<Inner>,
}

#[tonic::async_trait]
impl<Recent> proto::recent_mail_server::RecentMail for Adapter<Recent>
where
    Recent: RecentMail<Error = ErrorResponse>,
{
    async fn list_recent_messages(
        &self,
        request: Request<proto::ListRecentMessagesRequest>,
    ) -> Result<Response<proto::ListRecentMessagesResponse>, Status> {
        let (user, read) = convert::recent_read(request.into_inner()).map_err(malformed)?;
        let messages = self
            .inner
            .recent_messages(user, read)
            .await
            .map_err(status)?;
        Ok(Response::new(messages.into()))
    }
}

#[tonic::async_trait]
impl<Mailboxes> proto::agent_mailboxes_server::AgentMailboxes for Adapter<Mailboxes>
where
    Mailboxes: AgentMailboxes<Error = ErrorResponse>,
{
    async fn get_mailbox(
        &self,
        request: Request<proto::AgentRequest>,
    ) -> Result<Response<proto::GetMailboxResponse>, Status> {
        let agent = convert::agent(request.into_inner()).map_err(malformed)?;
        let mailbox = self.inner.mailbox(agent).await.map_err(status)?;
        Ok(Response::new(mailbox.into()))
    }

    async fn list_messages(
        &self,
        request: Request<proto::ListMessagesRequest>,
    ) -> Result<Response<proto::ListMessagesResponse>, Status> {
        let (agent, page) = convert::agent_page(request.into_inner()).map_err(malformed)?;
        let list = self.inner.messages(agent, page).await.map_err(status)?;
        Ok(Response::new(list.into()))
    }

    async fn get_message(
        &self,
        request: Request<proto::MessageRequest>,
    ) -> Result<Response<proto::GetMessageResponse>, Status> {
        let (agent, message_id) =
            convert::agent_message(request.into_inner()).map_err(malformed)?;
        let message = self
            .inner
            .message(agent, message_id)
            .await
            .map_err(status)?;
        Ok(Response::new(message.into()))
    }

    async fn list_indexed(
        &self,
        request: Request<proto::ListIndexedRequest>,
    ) -> Result<Response<proto::ListIndexedResponse>, Status> {
        let (agent, after) = convert::agent_after(request.into_inner()).map_err(malformed)?;
        let page = self
            .inner
            .indexed_messages(agent, after)
            .await
            .map_err(status)?;
        Ok(Response::new(page.into()))
    }

    async fn get_indexed(
        &self,
        request: Request<proto::MessageRequest>,
    ) -> Result<Response<proto::GetIndexedResponse>, Status> {
        let (agent, message_id) =
            convert::agent_message(request.into_inner()).map_err(malformed)?;
        let message = self
            .inner
            .indexed_message(agent, message_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::GetIndexedResponse {
            message: Some(message.into()),
        }))
    }

    async fn provision(
        &self,
        request: Request<proto::AgentRequest>,
    ) -> Result<Response<proto::ProvisionResponse>, Status> {
        let agent = convert::agent(request.into_inner()).map_err(malformed)?;
        self.inner.provision(agent).await.map_err(status)?;
        Ok(Response::new(proto::ProvisionResponse {}))
    }

    async fn release(
        &self,
        request: Request<proto::AgentRequest>,
    ) -> Result<Response<proto::ReleaseResponse>, Status> {
        let agent = convert::agent(request.into_inner()).map_err(malformed)?;
        self.inner.release(agent).await.map_err(status)?;
        Ok(Response::new(proto::ReleaseResponse {}))
    }
}

#[tonic::async_trait]
impl<Admin> proto::mail_admin_server::MailAdmin for Adapter<Admin>
where
    Admin: MailAdmin<Error = ErrorResponse>,
{
    async fn run(
        &self,
        request: Request<proto::RunMailCommandRequest>,
    ) -> Result<Response<proto::RunMailCommandResponse>, Status> {
        let command = request.into_inner().try_into().map_err(malformed)?;
        let outcome = self.inner.run(command).await.map_err(status)?;
        Ok(Response::new(outcome.into()))
    }
}

#[tonic::async_trait]
impl<Drafts> proto::draft_replies_server::DraftReplies for Adapter<Drafts>
where
    Drafts: DraftReplies<Error = ErrorResponse>,
{
    async fn draft_ahead(
        &self,
        request: Request<proto::DraftAheadRequest>,
    ) -> Result<Response<proto::DraftAheadResponse>, Status> {
        let (owner, thread_id) = convert::owner_thread(request.into_inner()).map_err(malformed)?;
        let outcome = self
            .inner
            .draft_ahead(owner, thread_id)
            .await
            .map_err(status)?;
        Ok(Response::new(outcome.into()))
    }
}
