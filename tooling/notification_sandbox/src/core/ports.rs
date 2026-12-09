//! Domain ports decoupling the inbound CLI session from concrete DB/Redis/AWS adapters.

use std::future::Future;

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::email_notification_digest::{
    StateMachineDecisionC,
    ports::{ClaimResult, MessageId},
};
use rootcause::Report;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::core::target::SigningSecret;

/// A prompt request sent from the background egress task to the foreground session.
pub(crate) struct PushPromptRequest {
    /// The endpoint ARN being pushed to.
    pub(crate) endpoint_arn: String,
    /// The mock SNS message ID that will be used if the push succeeds.
    pub(crate) message_id: String,
    /// Channel to send back whether the push succeeded.
    pub(crate) reply: oneshot::Sender<bool>,
}

/// Domain result of sending a sandbox notification through ingress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SendNotificationOutcome {
    Created {
        notification_id: Uuid,
        recipient_count: usize,
    },
    FilteredOut,
}

/// Outbound port executed by the interactive sandbox session.
pub(crate) trait SandboxBackend: Send + Sync {
    fn send_sandbox_notification(
        &self,
        recipient: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<SendNotificationOutcome, Report>> + Send;

    fn mark_message_as_failed(
        &self,
        message_id: MessageId,
    ) -> impl Future<Output = Result<StateMachineDecisionC, Report>> + Send;

    fn poll_email_digests(
        &self,
        signing_secret: &SigningSecret,
    ) -> impl Future<Output = Result<ClaimResult<()>, Report>> + Send;
}
