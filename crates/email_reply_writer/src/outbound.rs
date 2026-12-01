//! The reply model call through the shared model router and usage recorder.
use crate::domain::{ReplyModel, WriteReplyError};
use ai_usage::{UsageContext, UsageRecorder};
use std::sync::Arc;

/// Completes reply drafts with [`agent::complete`], recording usage through the
/// host's recorder.
pub struct AgentReplyModel {
    recorder: Arc<dyn UsageRecorder>,
}

impl AgentReplyModel {
    /// Record usage through `recorder`.
    pub fn new(recorder: Arc<dyn UsageRecorder>) -> Self {
        Self { recorder }
    }
}

impl ReplyModel for AgentReplyModel {
    async fn complete(
        &self,
        model: &str,
        system: &str,
        input: &str,
        usage: UsageContext,
    ) -> Result<String, WriteReplyError> {
        agent::complete(model, system, input, self.recorder.as_ref(), usage)
            .await
            .map_err(|_| {
                // The error's text can quote the thread; log only that it failed.
                tracing::warn!(error_kind = "completion", "reply draft completion failed");
                WriteReplyError::Model
            })
    }
}
