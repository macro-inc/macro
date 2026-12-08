//! The server side: [`add_services`] puts the email service's
//! [`RecentMail`], [`AgentMailboxes`], [`MailAdmin`] and [`DraftReplies`]
//! implementations on a `macro_rpc` server. Only a certificate of the
//! internal CA gets a connection; each call then checks that the service its
//! certificate names may make it ([`Rpc::allows`]), and answers a bare
//! `PERMISSION_DENIED` (no domain code: a deployment fault, not the user's)
//! otherwise. Every message is converted (malformed input answers
//! `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidRequest`](crate::ErrorCode::InvalidRequest)), and
//! every [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use tonic::{Request, Response, Status};

use crate::caller::{CallerService, Rpc};
use crate::convert;
use crate::errors::{EmailErrors, ErrorResponse};
use crate::generated as proto;
use crate::generated::agent_mailboxes_server::AgentMailboxesServer;
use crate::generated::draft_replies_server::DraftRepliesServer;
use crate::generated::mail_admin_server::MailAdminServer;
use crate::generated::recent_mail_server::RecentMailServer;
use crate::service::{AgentMailboxes, DraftReplies, MailAdmin, RecentMail};

/// Largest message either side encodes or decodes: a window of recent mail
/// (500 messages with snippets) or one message with its HTML.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// `$service`, a generated server, with the message limits and the
/// compression both sides use.
macro_rules! configured {
    ($service:expr) => {{
        let mut service = $service
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES);
        for encoding in macro_rpc::COMPRESSION {
            service = service
                .accept_compressed(encoding)
                .send_compressed(encoding);
        }
        service
    }};
}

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
    server
        .add_service(configured!(RecentMailServer::new(Adapter {
            inner: recent
        })))
        .add_service(configured!(AgentMailboxesServer::new(Adapter {
            inner: mailboxes,
        })))
        .add_service(configured!(MailAdminServer::new(Adapter { inner: admin })))
        .add_service(configured!(DraftRepliesServer::new(Adapter {
            inner: drafts
        })))
        .descriptor_set(crate::generated::FILE_DESCRIPTOR_SET)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<EmailErrors>(error.code, error.message)
}

/// Refuse `request` unless its connection's certificate names a service
/// that may make `rpc`.
fn authorize<Message>(request: &Request<Message>, rpc: Rpc) -> Result<(), Status> {
    let Some(peer) = PeerIdentity::of(request) else {
        return Err(refused(rpc, "the connection names no caller"));
    };
    let caller = CallerService::from_identity(peer.as_str()).map_err(|unknown| {
        tracing::warn!(identity = %peer.as_str(), rpc = <&str>::from(rpc), "unknown rpc caller");
        refused(rpc, &unknown.to_string())
    })?;
    if !rpc.allows(caller) {
        tracing::warn!(
            caller = <&str>::from(caller),
            rpc = <&str>::from(rpc),
            "rpc caller not allowed"
        );
        return Err(refused(
            rpc,
            &format!("{} may not call it", <&str>::from(caller)),
        ));
    }
    Ok(())
}

/// A refused caller is a deployment fault (a certificate or a policy row),
/// never the user's: it carries no domain code.
fn refused(rpc: Rpc, why: &str) -> Status {
    Status::permission_denied(format!("{}: {why}", <&str>::from(rpc)))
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
        authorize(&request, Rpc::ListRecentMessages)?;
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
        authorize(&request, Rpc::GetMailbox)?;
        let agent = convert::agent(request.into_inner()).map_err(malformed)?;
        let mailbox = self.inner.mailbox(agent).await.map_err(status)?;
        Ok(Response::new(mailbox.into()))
    }

    async fn list_messages(
        &self,
        request: Request<proto::ListMessagesRequest>,
    ) -> Result<Response<proto::ListMessagesResponse>, Status> {
        authorize(&request, Rpc::ListMessages)?;
        let (agent, page) = convert::agent_page(request.into_inner()).map_err(malformed)?;
        let list = self.inner.messages(agent, page).await.map_err(status)?;
        Ok(Response::new(list.into()))
    }

    async fn get_message(
        &self,
        request: Request<proto::MessageRequest>,
    ) -> Result<Response<proto::GetMessageResponse>, Status> {
        authorize(&request, Rpc::GetMessage)?;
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
        authorize(&request, Rpc::ListIndexed)?;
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
        authorize(&request, Rpc::GetIndexed)?;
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
        authorize(&request, Rpc::Provision)?;
        let agent = convert::agent(request.into_inner()).map_err(malformed)?;
        self.inner.provision(agent).await.map_err(status)?;
        Ok(Response::new(proto::ProvisionResponse {}))
    }

    async fn release(
        &self,
        request: Request<proto::AgentRequest>,
    ) -> Result<Response<proto::ReleaseResponse>, Status> {
        authorize(&request, Rpc::Release)?;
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
        authorize(&request, Rpc::RunMailCommand)?;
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
        authorize(&request, Rpc::DraftAhead)?;
        let (owner, thread_id) = convert::owner_thread(request.into_inner()).map_err(malformed)?;
        let outcome = self
            .inner
            .draft_ahead(owner, thread_id)
            .await
            .map_err(status)?;
        Ok(Response::new(outcome.into()))
    }
}
