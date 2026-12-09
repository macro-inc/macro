//! In-process [`cognition_core::Cognition`] over the harness's own tool-free
//! structured completion and Jev decision services.
//!
//! Mirrors `cognition_outbound::CognitionClient` plus the `/cognition/structured-completion`
//! and `/cognition/decisions` HTTP handlers without loopback HTTP overhead:
//! request bounds, retired-model resolution, model entitlement, offline schema
//! validation, quota admission, detached completion/decision execution,
//! 28-second total deadline, 1 MiB response cap, response shape validation, and
//! content-free tracing spans.

use crate::cognition::{
    api::tool_selection::structured_completion_prompt,
    model::stream::ToolSet,
    service::structured_completion::{
        ToolFreeCompletion, ToolFreeCompletionError, ToolFreeRequest,
    },
};
use agent_loop::structured_output::{CompletionThinking, DynamicSchema};
use ai_billing_core::{AiAdmissionError, AiAdmissionService};
use ai_chat_core::{ports::ModelAccessService, service::ModelAccessServiceImpl};
use async_trait::async_trait;
use cognition_core::{
    Cognition, CognitionError, DecisionRequest, DecisionResponse, GenerateObjectRequest,
    GenerateObjectResponse, ModelId,
};
use jev_classifier_core::{
    JevError,
    decisions::{DecisionError, DecisionService},
};
use macro_user_id::user_id::MacroUserIdStr;
use roles_and_permissions_core::{model::PermissionId, port::UserRolesAndPermissionsService};
use rootcause::Report;
use std::{collections::HashSet, io, sync::Arc, time::Duration};
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Matches `cognition_outbound::CognitionClient`'s complete-request deadline.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(28);
/// Matches `cognition_outbound::CognitionClient`'s response byte cap.
pub(crate) const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Counting sink that stops as soon as serialized JSON exceeds `limit` bytes,
/// avoiding buffering oversized responses.
struct BoundedCounter {
    len: usize,
    limit: usize,
}

impl io::Write for BoundedCounter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.len = self.len.saturating_add(buf.len());
        if self.len > self.limit {
            return Err(io::Error::other("response exceeds size limit"));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn exceeds_json_limit(value: &impl serde::Serialize, limit: usize) -> bool {
    let mut counter = BoundedCounter { len: 0, limit };
    serde_json::to_writer(&mut counter, value).is_err()
}

/// Borrowed mirror of the `/structured-completion` HTTP response envelope so
/// the 1 MiB response cap counts the exact same wire bytes as `CognitionClient`.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CompletionResponseEnvelope<'a> {
    outcome: CompletionOutcomeEnvelope<'a>,
    tool_activity: &'static [()],
}

#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum CompletionOutcomeEnvelope<'a> {
    Completed { result: &'a serde_json::Value },
}

/// In-process implementation of [`cognition_core::Cognition`] backed directly
/// by the harness's permissions, admission, tool-free completion, and decision
/// services.
#[derive(Clone)]
pub struct InProcessCognition<P> {
    user_permissions: P,
    ai_admission: Arc<dyn AiAdmissionService>,
    tool_free_completions: Arc<dyn ToolFreeCompletion>,
    decisions: Arc<dyn DecisionService>,
    default_model: ModelId,
    timeout: Duration,
}

impl<P: UserRolesAndPermissionsService> InProcessCognition<P> {
    /// Construct with the shared default free model and 28-second deadline,
    /// matching `agent_tools::build_cognition_tool_context`.
    pub fn new(
        user_permissions: P,
        ai_admission: Arc<dyn AiAdmissionService>,
        tool_free_completions: Arc<dyn ToolFreeCompletion>,
        decisions: Arc<dyn DecisionService>,
    ) -> Result<Self, Report> {
        let default_model = ModelId::try_from(ai_chat_core::models::FREE_MODEL.to_owned())?;
        Ok(Self {
            user_permissions,
            ai_admission,
            tool_free_completions,
            decisions,
            default_model,
            timeout: REQUEST_TIMEOUT,
        })
    }

    #[tracing::instrument(
        name = "cognition",
        skip_all,
        fields(operation = "generate_object"),
        err
    )]
    async fn generate_object_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        request: GenerateObjectRequest,
    ) -> Result<GenerateObjectResponse, Report> {
        request.validate()?;
        let requested_model = request
            .model
            .as_ref()
            .unwrap_or(&self.default_model)
            .as_str()
            .to_owned();

        let work = async {
            // A caller that has not reloaded since a model retired still names it.
            let model =
                agent_loop::current_model(&requested_model, ai_chat_core::models::CHAT_MODELS)
                    .to_owned();
            let permissions = self
                .user_permissions
                .get_user_permissions(user)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to load user permissions");
                })
                .map_err(|_| CognitionError::InvalidResponse)?;
            let professional = permissions.contains(&PermissionId::ReadProfessionalFeatures);
            if !ModelAccessServiceImpl.has_access(professional, &model) {
                return Err(CognitionError::Forbidden.into());
            }

            let schema = DynamicSchema {
                name: "result".to_owned(),
                schema: request.schema,
                description: None,
            };
            agent_loop::structured_output::validate_schema(&schema)
                .map_err(|_| CognitionError::Rejected)?;

            // A generation session's completions are its own work, recorded with it
            // and never counted against the person's allowance.
            let scope = agent_attribution::context::current_scope();
            let session = (scope == Some(agent_attribution::scope::SessionScope::Generation))
                .then(agent_attribution::context::current_session)
                .flatten();
            let feature = if session.is_some() {
                ai_usage_core::AiFeature::NonBillableAgentSession
            } else {
                ai_usage_core::AiFeature::DynamicCompletionsApi
            };

            self.ai_admission
                .admit(user, feature)
                .await
                .map_err(map_admission_error)?;

            let system_prompt = structured_completion_prompt(
                &ToolSet::None,
                &agent_prompts::BASE_PROMPT,
                request.system.as_deref(),
                &[],
            );
            let tool_free_request = ToolFreeRequest {
                model,
                system_prompt,
                prompt: request.prompt,
                schema,
                thinking: CompletionThinking::Default,
                session,
            };
            // Match the HTTP boundary: an in-process caller inside an active
            // `AgentLoop` turn carries the outer session's `MeteringContext`
            // (different feature/entity), which must not collide with this
            // child `DynamicCompletionsApi` operation. Preserve attribution,
            // content withholding, and the current trace span across the hop.
            let result = if agent_loop::MeteringContext::current().is_some() {
                let completions = Arc::clone(&self.tool_free_completions);
                let owner = user.clone();
                let withheld = genai_telemetry::content_withheld();
                tokio::spawn(agent_attribution::context::capture(Box::pin(
                    genai_telemetry::withhold_content_if(withheld, async move {
                        completions.complete(owner, tool_free_request).await
                    })
                    .instrument(tracing::Span::current()),
                )))
                .await
                .map_err(|_| CognitionError::InvalidResponse)?
                .map_err(map_tool_free_error)?
            } else {
                self.tool_free_completions
                    .complete(user.clone(), tool_free_request)
                    .await
                    .map_err(map_tool_free_error)?
            };

            let envelope = CompletionResponseEnvelope {
                outcome: CompletionOutcomeEnvelope::Completed { result: &result },
                tool_activity: &[],
            };
            if exceeds_json_limit(&envelope, MAX_RESPONSE_BYTES) {
                return Err(CognitionError::ResponseTooLarge.into());
            }
            if !result.is_object() {
                return Err(CognitionError::InvalidResponse.into());
            }
            Ok(GenerateObjectResponse { object: result })
        };

        tokio::time::timeout(self.timeout, work)
            .await
            .map_err(|_| CognitionError::Timeout)?
    }

    #[tracing::instrument(name = "cognition", skip_all, fields(operation = "decide"), err)]
    async fn decide_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, Report> {
        request.validate()?;
        let expected_keys: HashSet<String> = request.questions.keys().cloned().collect();

        let work = async {
            let response = self
                .decisions
                .decide(user.clone(), request)
                .await
                .map_err(map_decision_error)?;

            if exceeds_json_limit(&response, MAX_RESPONSE_BYTES) {
                return Err(CognitionError::ResponseTooLarge.into());
            }
            if response.probabilities.len() != expected_keys.len()
                || response.probabilities.iter().any(|(name, probability)| {
                    !expected_keys.contains(name)
                        || !probability.is_finite()
                        || !(0.0..=1.0).contains(probability)
                })
            {
                return Err(CognitionError::InvalidResponse.into());
            }
            Ok(response)
        };

        tokio::time::timeout(self.timeout, work)
            .await
            .map_err(|_| CognitionError::Timeout)?
    }
}

#[async_trait]
impl<P: UserRolesAndPermissionsService> Cognition for InProcessCognition<P> {
    async fn generate_object(
        &self,
        user: &MacroUserIdStr<'static>,
        request: GenerateObjectRequest,
    ) -> Result<GenerateObjectResponse, Report> {
        self.generate_object_inner(user, request).await
    }

    async fn decide(
        &self,
        user: &MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, Report> {
        self.decide_inner(user, request).await
    }
}

fn map_admission_error(error: AiAdmissionError) -> CognitionError {
    match error {
        AiAdmissionError::Denied(_) => CognitionError::AllowanceExceeded,
        AiAdmissionError::Unavailable => CognitionError::Busy,
    }
}

fn map_tool_free_error(error: ToolFreeCompletionError) -> CognitionError {
    match error {
        ToolFreeCompletionError::Busy => CognitionError::Busy,
        ToolFreeCompletionError::Timeout => CognitionError::Timeout,
        ToolFreeCompletionError::Failed(_) => CognitionError::InvalidResponse,
    }
}

fn map_decision_error(error: DecisionError) -> CognitionError {
    match error {
        DecisionError::InvalidRequest(_) => CognitionError::Rejected,
        DecisionError::Admission(admission) => map_admission_error(admission),
        DecisionError::Unavailable | DecisionError::Busy => CognitionError::Busy,
        DecisionError::Timeout => CognitionError::Timeout,
        DecisionError::Provider(jev) => match jev {
            JevError::Unavailable => CognitionError::Busy,
            JevError::NoQuestions
            | JevError::TooManyQuestions
            | JevError::Rejected
            | JevError::InvalidResponse => CognitionError::InvalidResponse,
        },
        DecisionError::Failed => CognitionError::InvalidResponse,
    }
}
