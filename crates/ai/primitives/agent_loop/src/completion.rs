//! One-shot completion — send a prompt and get a string response.
//!
//! This is the non-streaming API layer: routing only resolves a model, and the
//! actual prompting lives here.
mod finished;
#[cfg(test)]
mod test;

use finished::TrackFinish;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::model::metering::{MeteringContext, WireProtocol};
use crate::model::router::{ModelRouter, RoutedModel};
use crate::model::usage_amount::usage_amount;
use crate::telemetry::{ChatSpanHook, GenAiContext, TracedModel};
use genai_telemetry::ContentPolicy;
use rig_agent::agent::{AgentBuilder, PromptResponse};
use rig_agent::completion::{Prompt, PromptError};
use rig_core::OneOrMany;
use rig_core::completion::{CompletionError, CompletionModel};
use rig_core::message::Message;
use {ai_usage_core::UsageContext, ai_usage_core::UsageRecorder};

const ONE_SHOT_MAX_TOKENS: u64 = 16_000;

/// Send a system prompt + user message and return the model's text response.
///
/// This is the simple, non-streaming path for one-shot tasks like
/// summarization. `model` is anything stringifiable to an api id — an
/// [`AgentModel`](crate::AgentModel) or a raw string from the frontend.
///
/// Aggregate analytics are recorded against `ctx` on success. A recorder's optional
/// tracking capability binds observational HTTP-attempt recording automatically.
/// Activated traffic must run inside a [`MeteringContext::scope`]; each attempt is authorized
/// and its evidence persisted before SDK or structured-output parsing.
#[tracing::instrument(skip(model, system_prompt, user_message, recorder, ctx), err)]
pub async fn complete<M: ToString>(
    model: M,
    system_prompt: &str,
    user_message: &str,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    complete_once(
        model,
        system_prompt,
        user_message,
        None,
        false,
        recorder,
        ctx,
        false,
    )
    .await
}

/// A one-shot answer that must finish naturally before it replaces user content.
/// Token-limited, filtered, or otherwise incomplete answers are rejected.
#[tracing::instrument(skip_all)]
pub async fn complete_without_truncation<M: ToString>(
    model: M,
    system_prompt: &str,
    user_message: &str,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    complete_once(
        model,
        system_prompt,
        user_message,
        None,
        false,
        recorder,
        ctx,
        true,
    )
    .await
}

/// One-shot completion with provider parameters and optional content-free telemetry.
/// This uses the same financial admission and usage recording as [`complete`].
// Provider errors can echo response content. The calling domain records a safe
// error category instead of letting this span log the raw provider error.
#[tracing::instrument(skip_all)]
pub async fn complete_with_params<M: ToString>(
    model: M,
    system_prompt: &str,
    user_message: &str,
    additional_params: Option<serde_json::Value>,
    suppress_content_telemetry: bool,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    complete_once(
        model,
        system_prompt,
        user_message,
        additional_params,
        suppress_content_telemetry,
        recorder,
        ctx,
        false,
    )
    .await
}

/// The body of the one-shot completions above, under each one's own span.
#[allow(clippy::too_many_arguments)]
async fn complete_once<M: ToString>(
    model: M,
    system_prompt: &str,
    user_message: &str,
    additional_params: Option<serde_json::Value>,
    suppress_content_telemetry: bool,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
    require_complete: bool,
) -> anyhow::Result<String> {
    MeteringContext::require_usage(&ctx)?;
    let metering = MeteringContext::for_operation(recorder, &ctx);
    MeteringContext::carry(metering, async {
        let model = model.to_string();
        let routed = ModelRouter::shared()?.route_or_default(&model)?;
        let telemetry = telemetry_for(&ctx, &routed, suppress_content_telemetry);
        let protocol = routed.protocol();
        let finished = Arc::new(AtomicBool::new(false));
        let response = match routed {
            RoutedModel::Anthropic(m) => {
                prompt_once(
                    TracedModel::new(
                        TrackFinish::new(m.completion(), finished.clone()),
                        telemetry.clone(),
                    ),
                    system_prompt,
                    user_message,
                    telemetry,
                    additional_params.clone(),
                )
                .await?
            }
            RoutedModel::Gemini(m) => {
                prompt_once(
                    TracedModel::new(
                        TrackFinish::new(m.completion(), finished.clone()),
                        telemetry.clone(),
                    ),
                    system_prompt,
                    user_message,
                    telemetry,
                    additional_params.clone(),
                )
                .await?
            }
            RoutedModel::OpenAiChatCompletions(m) => {
                prompt_once(
                    TracedModel::new(
                        TrackFinish::new(m.completion(), finished.clone()),
                        telemetry.clone(),
                    ),
                    system_prompt,
                    user_message,
                    telemetry,
                    additional_params.clone(),
                )
                .await?
            }
            RoutedModel::OpenAiResponses(m) => {
                prompt_once(
                    TracedModel::new(
                        TrackFinish::new(m.completion(), finished.clone()),
                        telemetry.clone(),
                    ),
                    system_prompt,
                    user_message,
                    telemetry,
                    additional_params,
                )
                .await?
            }
        };
        record_and_finish(
            recorder,
            ctx,
            model,
            protocol,
            response,
            require_complete.then(|| finished.load(Ordering::Relaxed)),
        )
    })
    .await
}

/// Send a system prompt + conversation history and return the model's text
/// response.
///
/// Usage is recorded against `ctx` via `recorder`, as in [`complete`].
#[tracing::instrument(skip(model, system_prompt, messages, recorder, ctx), err)]
pub async fn complete_with_history<M: ToString>(
    model: M,
    system_prompt: &str,
    messages: Vec<Message>,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    complete_with_history_and_params(model, system_prompt, messages, None, recorder, ctx).await
}

/// A metered one-shot completion with provider-specific request parameters.
///
/// Callers may supply structured-output or reasoning settings supported by the
/// selected provider. Routing, financial authorization, tracing and usage
/// recording follow the same path as [`complete_with_history`].
#[tracing::instrument(skip_all, err)]
pub async fn complete_with_history_and_params<M: ToString>(
    model: M,
    system_prompt: &str,
    messages: Vec<Message>,
    additional_params: Option<serde_json::Value>,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    MeteringContext::require_usage(&ctx)?;
    let metering = MeteringContext::for_operation(recorder, &ctx);
    MeteringContext::carry(metering, async {
        let model = model.to_string();
        let routed = ModelRouter::shared()?.route_or_default(&model)?;
        let telemetry = telemetry_for(&ctx, &routed, false);
        let protocol = routed.protocol();
        let response = match routed {
            RoutedModel::Anthropic(m) => {
                prompt_with_history(
                    TracedModel::new(m.completion(), telemetry.clone()),
                    system_prompt,
                    messages,
                    telemetry,
                    additional_params,
                )
                .await?
            }
            RoutedModel::Gemini(m) => {
                prompt_with_history(
                    TracedModel::new(m.completion(), telemetry.clone()),
                    system_prompt,
                    messages,
                    telemetry,
                    additional_params,
                )
                .await?
            }
            RoutedModel::OpenAiChatCompletions(m) => {
                prompt_with_history(
                    TracedModel::new(m.completion(), telemetry.clone()),
                    system_prompt,
                    messages,
                    telemetry,
                    additional_params,
                )
                .await?
            }
            RoutedModel::OpenAiResponses(m) => {
                prompt_with_history(
                    TracedModel::new(m.completion(), telemetry.clone()),
                    system_prompt,
                    messages,
                    telemetry,
                    additional_params,
                )
                .await?
            }
        };
        record(recorder, ctx, model, protocol, &response);
        Ok(response.output)
    })
    .await
}

/// Ask `model` to answer `instruction` about one image and return its text.
///
/// `image_bytes` are the original file. They are downscaled to WebP before the
/// model sees them. Token usage is recorded the same way as [`complete`].
#[tracing::instrument(skip(model, system_prompt, image_bytes, recorder, ctx), err)]
pub async fn complete_about_image<M: ToString>(
    model: M,
    system_prompt: &str,
    instruction: &str,
    image_bytes: Vec<u8>,
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
) -> anyhow::Result<String> {
    let message = image_user_message(instruction, image_bytes)?;
    complete_with_history(model, system_prompt, vec![message], recorder, ctx).await
}

/// A user turn whose text is `instruction` and whose second block is the image.
pub(crate) fn image_user_message(
    instruction: &str,
    image_bytes: Vec<u8>,
) -> anyhow::Result<Message> {
    use attachment::image::ImageData;
    use rig_core::message::{ImageMediaType, UserContent};

    let ImageData::Base64(image) = ImageData::try_from_bytes(image_bytes)? else {
        anyhow::bail!("image bytes did not normalize to a base64 image");
    };
    let content = OneOrMany::many([
        UserContent::text(instruction),
        UserContent::image_base64(
            image.base64_data().to_owned(),
            Some(ImageMediaType::WEBP),
            None,
        ),
    ])?;
    Ok(Message::User { content })
}

/// GenAI telemetry for a one-shot completion: named after the feature making
/// it, reporting the routed model, with no conversation (a one-shot has none).
fn telemetry_for(
    ctx: &UsageContext,
    routed: &RoutedModel<'_>,
    suppress_content: bool,
) -> GenAiContext {
    let policy = if suppress_content {
        ContentPolicy::disabled()
    } else {
        ContentPolicy::current()
    };
    let telemetry = GenAiContext::new(None, ctx.feature.to_string(), policy, true);
    telemetry.set_model(routed.provider(), routed.model_name());
    telemetry
}

/// Record aggregate analytics only, never financial evidence.
fn record(
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
    model: String,
    protocol: WireProtocol,
    response: &PromptResponse,
) {
    recorder.record(ctx.into_event(model, usage_amount(protocol, &response.usage)));
}

// Record consumed usage even when a partial answer cannot replace user content.
fn record_and_finish(
    recorder: &dyn UsageRecorder,
    ctx: UsageContext,
    model: String,
    protocol: WireProtocol,
    response: PromptResponse,
    finished: Option<bool>,
) -> anyhow::Result<String> {
    record(recorder, ctx, model, protocol, &response);
    anyhow::ensure!(
        finished != Some(false),
        "the model did not finish its answer"
    );
    Ok(response.output)
}

/// Build a toolless agent and prompt it with a single user message.
///
/// The model is a [`TracedModel`]; `telemetry` also drives the hook that
/// records the model's output on the `chat` span.
async fn prompt_once<M: CompletionModel + 'static>(
    completion_model: M,
    system_prompt: &str,
    user_message: &str,
    telemetry: GenAiContext,
    additional_params: Option<serde_json::Value>,
) -> anyhow::Result<PromptResponse> {
    let mut builder = AgentBuilder::new(completion_model)
        .name(telemetry.agent_name())
        .record_content_telemetry(false)
        .preamble(system_prompt)
        .max_tokens(ONE_SHOT_MAX_TOKENS);
    if let Some(params) = additional_params {
        builder = builder.additional_params(params);
    }
    let agent = builder.build();

    agent
        .prompt(user_message)
        .extended_details()
        .add_hook(ChatSpanHook(telemetry))
        .await
        .map_err(failure)
}

/// Build a toolless agent and prompt it with the last message of `messages`,
/// using the rest as history.
async fn prompt_with_history<M: CompletionModel + 'static>(
    completion_model: M,
    system_prompt: &str,
    messages: Vec<Message>,
    telemetry: GenAiContext,
    additional_params: Option<serde_json::Value>,
) -> anyhow::Result<PromptResponse> {
    let mut builder = AgentBuilder::new(completion_model)
        .name(telemetry.agent_name())
        .record_content_telemetry(false)
        .preamble(system_prompt)
        .max_tokens(ONE_SHOT_MAX_TOKENS);
    if let Some(params) = additional_params {
        builder = builder.additional_params(params);
    }
    let agent = builder.build();

    let Some((prompt, history)) = messages.split_last() else {
        anyhow::bail!("messages must not be empty");
    };

    agent
        .prompt(prompt.clone())
        .extended_details()
        .history(history.to_vec())
        .add_hook(ChatSpanHook(telemetry))
        .await
        .map_err(failure)
}

/// A failed model call as its caller gets it. Inside
/// [`genai_telemetry::withhold_content`] that is only the kind of failure:
/// the model library's text can quote the request or the answer (a
/// provider's error body, a response it couldn't read), and each caller up
/// the stack records the error it is handed.
fn failure(error: PromptError) -> anyhow::Error {
    if !genai_telemetry::content_withheld() {
        return error.into();
    }
    let kind = match &error {
        PromptError::CompletionError(error) => match error {
            CompletionError::HttpError(_) => "an HTTP error",
            CompletionError::JsonError(_) => "a JSON error",
            CompletionError::UrlError(_) => "a URL error",
            CompletionError::RequestError(_) => "a request error",
            CompletionError::ResponseError(_) => "a response error",
            CompletionError::ProviderError(_) => "a provider error",
            _ => "a completion error",
        },
        _ => "a prompt error",
    };
    anyhow::anyhow!(
        "the model call failed with {kind}; its text is withheld with the call's content"
    )
}
