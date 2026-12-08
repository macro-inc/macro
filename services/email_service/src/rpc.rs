//! The internal API other services call over gRPC: this service's
//! implementation of `email_service_rpc`'s [`RecentMail`] and
//! [`DraftReplies`] (the agent mailbox half is `agent_mailbox_inbound::rpc`),
//! and the mTLS listener that serves all four beside the HTTP API.
//!
//! [`RecentMail`]: email_service_rpc::RecentMail
//! [`DraftReplies`]: email_service_rpc::DraftReplies

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chrono::Utc;
use email_core::draft_reply::{
    DraftReplyError, DraftReplyInput, DraftReplyOutcome, DraftReplyTrigger, SkipReason,
};
use email_core::recent_inbox::{DEFAULT_SNIPPET_CHARS, WindowRead};
use email_service_rpc::api::{
    DraftAheadOutcome, DraftSkipReason, MacroUserIdStr, RecentInboxMessagesResponse, RecentRead,
};
use email_service_rpc::{ErrorCode, ErrorResponse};
use macro_env::Environment;
use macro_rpc::tls::InternalRpcCredentials;
use service_urls::EmailServiceRpcUrl;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::api::context::RecentInboxSvc;
use crate::composition::DraftReplies;
use crate::composition::agent_mailboxes::{AgentMailboxSvc, MailAdminSvc};

#[cfg(test)]
mod test;

/// How long internal calls in flight may run on at shutdown. A `mail`
/// command may walk every mailbox (its callers allow it 120 s) and is never
/// retried, so this is as long as ECS's 120 s stop timeout allows, less the
/// time to exit.
const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(110);
/// How long a caller's connection lives before the server asks it to
/// reconnect. Callers reach this service through a layer-4 NLB, which
/// balances connections, not calls: without an age a caller stays pinned to
/// one task through scale-outs and deploys.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// How long calls in flight run on once a connection is past its age: the
/// longest deadline a caller sets (`mail`, 120 s), so ageing never cuts a call
/// that is sent only once.
const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(120);

/// The port the internal gRPC API listens on: its typed address's. Locally
/// that honours `OVERRIDE_EMAIL_SERVICE_RPC_URL`, so parallel end-to-end
/// stacks each listen on their own (`:0` picks a free one).
pub(crate) fn listen_port(environment: Environment) -> anyhow::Result<u16> {
    let url = if matches!(environment, Environment::Local) {
        EmailServiceRpcUrl::new_for_environment(environment)?
    } else {
        EmailServiceRpcUrl::default_for_environment(environment)
    };
    url.parse_url()
        .context("the email service's RPC URL is invalid")?
        .port_or_known_default()
        .context("the email service's RPC URL names no port")
}

/// Recent mail and drafts ahead of time, over this service's own domain
/// services.
pub(crate) struct EmailRpc {
    /// Live reads of the user's own mailboxes.
    pub(crate) recent_inbox: Arc<RecentInboxSvc>,
    /// Reply drafts.
    pub(crate) draft_replies: Arc<DraftReplies>,
}

impl email_service_rpc::RecentMail for EmailRpc {
    type Error = ErrorResponse;

    #[tracing::instrument(name = "email.rpc.recent_messages", skip_all)]
    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
        let read = match read {
            RecentRead::Newest {
                limit,
                snippet_chars,
            } => {
                self.recent_inbox
                    .read(&user, limit, snippet_chars.unwrap_or(DEFAULT_SNIPPET_CHARS))
                    .await
            }
            RecentRead::Window(window) => {
                self.recent_inbox
                    .read_window(
                        &user,
                        WindowRead {
                            folder: window.folder,
                            days: window.days,
                            limit: window.limit,
                            texts: window.texts,
                            snippet_chars: window.snippet_chars,
                        },
                        Utc::now(),
                    )
                    .await
            }
        };
        let messages = read.map_err(|error| {
            tracing::error!(error = %error, "the user's inboxes could not be read");
            ErrorResponse::new(ErrorCode::Internal, "the user's inboxes could not be read")
        })?;
        Ok(RecentInboxMessagesResponse {
            messages: messages.messages,
            unreadable_mailboxes: messages.unreadable_mailboxes,
        })
    }
}

/// A draft's failure as the RPC answers it. The message never quotes mail.
fn draft_error(error: DraftReplyError) -> ErrorResponse {
    let message = error.to_string();
    let code = match error {
        DraftReplyError::InvalidInput => ErrorCode::InvalidRequest,
        DraftReplyError::Disabled => ErrorCode::Forbidden,
        DraftReplyError::ThreadNotFound => ErrorCode::NotFound,
        DraftReplyError::NothingToReply | DraftReplyError::Refused => ErrorCode::Refused,
        DraftReplyError::UsageLimit { .. } => ErrorCode::LimitReached,
        DraftReplyError::BillingUnavailable | DraftReplyError::Timeout => ErrorCode::Unavailable,
        DraftReplyError::Upstream(_) => ErrorCode::Upstream,
        DraftReplyError::Internal(report) => {
            tracing::error!(error = ?report, "draft reply failed");
            return ErrorResponse::new(ErrorCode::Internal, "internal");
        }
    };
    ErrorResponse::new(code, message)
}

fn draft_outcome(outcome: DraftReplyOutcome) -> Result<DraftAheadOutcome, ErrorResponse> {
    Ok(match outcome {
        DraftReplyOutcome::Created(saved) => DraftAheadOutcome::Created {
            draft_id: saved.draft_id,
        },
        DraftReplyOutcome::Existing { draft_id } => DraftAheadOutcome::Existing { draft_id },
        DraftReplyOutcome::Skipped(reason) => DraftAheadOutcome::Skipped(match reason {
            SkipReason::AheadOff => DraftSkipReason::AheadOff,
            SkipReason::DailyCap => DraftSkipReason::DailyCap,
            SkipReason::ThreadHasDraft => DraftSkipReason::ThreadHasDraft,
        }),
        DraftReplyOutcome::Rewritten(_) => {
            tracing::error!("draft-ahead unexpectedly produced an inline rewrite outcome");
            return Err(ErrorResponse::new(ErrorCode::Internal, "internal"));
        }
    })
}

impl email_service_rpc::DraftReplies for EmailRpc {
    type Error = ErrorResponse;

    #[tracing::instrument(name = "email.rpc.draft_ahead", skip_all, fields(%thread_id))]
    async fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<DraftAheadOutcome, ErrorResponse> {
        self.draft_replies
            .draft(
                owner,
                thread_id,
                DraftReplyTrigger::Ahead,
                Utc::now(),
                DraftReplyInput::default(),
            )
            .await
            .map_err(draft_error)
            .and_then(draft_outcome)
    }
}

/// The internal gRPC API, served on its own port until [`Self::stop`].
pub(crate) struct InternalRpcServer {
    tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Serve the four services on `port` with mTLS under the internal CA. A
    /// certificate, key or CA bundle that does not parse, or a port already
    /// taken, fails startup.
    pub(crate) async fn start(
        credentials: &InternalRpcCredentials,
        email: Arc<EmailRpc>,
        agent_mailboxes: Arc<AgentMailboxSvc>,
        mail_admin: Arc<MailAdminSvc>,
        port: u16,
    ) -> anyhow::Result<Self> {
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;
        let settings = macro_rpc::server::ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let server = email_service_rpc::server::add_services(
            macro_rpc::server::ServerBuilder::new(settings),
            Arc::clone(&email),
            Arc::new(agent_mailbox_inbound::rpc::AgentMailboxRpc {
                service: agent_mailboxes,
            }),
            Arc::new(agent_mailbox_inbound::rpc::MailAdminRpc { admin: mail_admin }),
            email,
        )
        .build()
        .await
        .context("failed to build the internal gRPC server")?;
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        let port = listener.local_addr()?.port();
        tracing::info!(port, "internal gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting, and wait (bounded) for the calls in flight.
    pub(crate) async fn stop(self) {
        self.stop.cancel();
        if tokio::time::timeout(INTERNAL_RPC_DRAIN_TIMEOUT, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for internal gRPC calls to finish"
            );
        }
    }
}
