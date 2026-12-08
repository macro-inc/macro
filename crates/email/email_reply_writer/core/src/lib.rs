#![deny(missing_docs)]
//! Writes the reply a person would send to the latest message of one of their
//! email threads, for Mail's Draft reply. The caller reads the thread and saves
//! the draft; this only picks the model the person may use, meters it, and
//! returns the text.

use ai_billing_core::{AiAdmissionError, AiAdmissionService};
use ai_usage_core::{AiFeature, UsageContext};
use chrono::NaiveDate;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::{fmt::Write as _, future::Future, sync::Arc, time::Duration};
use tracing::field::Empty;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Most messages one request reads.
pub const MAX_THREAD_MESSAGES: usize = 10;
/// Most characters of text one message carries.
pub const MAX_MESSAGE_CHARS: usize = 4_000;
/// Most characters of a thread's subject or of a sender's name.
pub const MAX_LINE_CHARS: usize = 300;
/// Longest reply kept; a model that runs on past this is cut at a line break.
const MAX_REPLY_CHARS: usize = 6_000;
/// Rewrites preserve long drafts; an oversized replacement is refused, never cut.
const MAX_REWRITE_CHARS: usize = 40_000;
/// How long a write may take, from the plan check through the model's reply.
/// Under the email service's 30 s wait, so a reply it stopped waiting for is
/// never written, and billed, afterwards.
pub const MODEL_DEADLINE: Duration = Duration::from_secs(25);

/// Who asked for the draft: the person, or the Focus worker ahead of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ReplyTrigger {
    /// The person pressed Draft reply.
    Click,
    /// Written for a Focus thread that needs a reply, before it was opened.
    Ahead,
}

/// One message of the thread, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyMessage {
    /// Whether the person who owns the inbox wrote it.
    pub from_owner: bool,
    /// The sender's display name, when the message has one.
    pub from_name: Option<String>,
    /// The calendar day it was written.
    pub written_on: NaiveDate,
    /// Its own words, without quoted history.
    pub text: String,
}

/// A thread to write a reply for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteReplyRequest {
    /// Thread the usage is attributed to.
    pub thread_id: Uuid,
    /// Subject, as context.
    pub subject: Option<String>,
    /// Messages to read, oldest first; the reply answers the last.
    pub messages: Vec<ReplyMessage>,
    /// The model the person chose for this kind of draft; absent for the
    /// free model.
    pub model: Option<String>,
    /// Who asked.
    pub trigger: ReplyTrigger,
    /// What the person wants to say or change.
    pub instruction: Option<String>,
    /// Current composer text, when rewriting an existing draft.
    pub current_draft: Option<String>,
}

/// The reply body, and what wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteReplyResponse {
    /// Plain text, paragraphs separated by blank lines.
    pub text: String,
    /// The model that wrote it.
    pub model: String,
    /// Whether it was billed to the person's AI allowance.
    pub billable: bool,
}

/// Why no reply was written.
#[derive(Debug, thiserror::Error)]
pub enum WriteReplyError {
    /// The request is empty or exceeds the bounds above.
    #[error("invalid reply request")]
    InvalidRequest,
    /// AI billing refused a billed draft, or couldn't be asked.
    #[error(transparent)]
    Admission(#[from] Box<AiAdmissionError>),
    /// The model answered with nothing usable.
    #[error("the model wrote no reply")]
    Refused,
    /// The model call failed.
    #[error("the reply could not be written")]
    Model,
    /// The write took longer than [`MODEL_DEADLINE`].
    #[error("the reply took too long")]
    Timeout,
}

impl From<AiAdmissionError> for WriteReplyError {
    fn from(error: AiAdmissionError) -> Self {
        Self::Admission(Box::new(error))
    }
}

/// The models a person may choose for drafts, as the host's chat catalog
/// names them.
#[derive(Debug, Clone, Copy)]
pub struct ModelCatalog {
    /// The model every plan gets, never billed for drafts.
    pub free: &'static str,
    /// Every model offered to paid plans.
    pub offered: &'static [&'static str],
    /// The model a stored choice runs on now: a retired model's replacement.
    pub current: fn(&str) -> &str,
}

/// Whether a person is on a paid plan. Object-safe: the harness hands in its
/// entitlements.
#[async_trait::async_trait]
pub trait PaidPlans: Send + Sync + 'static {
    /// Whether the person is on a paid plan.
    async fn paid(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report>;
}

/// The model call.
pub trait ReplyModel: Send + Sync + 'static {
    /// Complete `input` under `system` on `model`, metered against `usage`.
    fn complete(
        &self,
        model: &str,
        system: &str,
        input: &str,
        usage: UsageContext,
    ) -> impl Future<Output = Result<String, WriteReplyError>> + Send;
}

/// How the model is asked to write the reply.
const SYSTEM_PROMPT: &str = include_str!("prompt.md");

/// Writes reply drafts for the owner of a thread, on the model their setting
/// names when their plan includes it, billed to them; otherwise on the free
/// model, recorded but never billed.
pub struct ReplyWriterService<M> {
    model: M,
    catalog: ModelCatalog,
    plans: Arc<dyn PaidPlans>,
    admission: Arc<dyn AiAdmissionService>,
}

/// The model a draft runs on and whether it is billed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChosenModel {
    pub(crate) model: String,
    pub(crate) billable: bool,
}

impl<M: ReplyModel> ReplyWriterService<M> {
    /// Compose the model call with the host's catalog, plans and admission.
    pub fn new(
        model: M,
        catalog: ModelCatalog,
        plans: Arc<dyn PaidPlans>,
        admission: Arc<dyn AiAdmissionService>,
    ) -> Self {
        Self {
            model,
            catalog,
            plans,
            admission,
        }
    }

    /// Write the reply for `owner`'s thread.
    #[tracing::instrument(
        name = "email.draft_reply.write",
        skip_all,
        err,
        fields(
            thread_id = %request.thread_id,
            trigger = <&str>::from(request.trigger),
            messages = request.messages.len() as i64,
            instruction_chars = request.instruction.as_ref().map_or(0, |s| s.chars().count()) as i64,
            current_draft_chars = request.current_draft.as_ref().map_or(0, |s| s.chars().count()) as i64,
            gen_ai.request.model = Empty,
            billable = Empty,
            reply_chars = Empty,
        )
    )]
    pub async fn write(
        &self,
        owner: MacroUserIdStr<'static>,
        request: WriteReplyRequest,
    ) -> Result<WriteReplyResponse, WriteReplyError> {
        validate(&request)?;
        tokio::time::timeout(MODEL_DEADLINE, self.write_in_time(owner, request))
            .await
            .map_err(|_| WriteReplyError::Timeout)?
    }

    /// The plan check, admission and completion that [`MODEL_DEADLINE`] bounds.
    async fn write_in_time(
        &self,
        owner: MacroUserIdStr<'static>,
        request: WriteReplyRequest,
    ) -> Result<WriteReplyResponse, WriteReplyError> {
        let chosen = self.choose(&owner, request.model.as_deref()).await;
        let span = tracing::Span::current();
        span.record("gen_ai.request.model", chosen.model.as_str());
        span.record("billable", chosen.billable);

        let feature = if chosen.billable {
            AiFeature::EmailDraftReply
        } else {
            AiFeature::EmailDraftReplyFree
        };
        self.admission.admit(&owner, feature).await?;
        let usage = UsageContext::new(feature, owner).with_entity(Some(request.thread_id));
        let input = model_input(&request);
        // The call reads the person's mail: its spans carry no content.
        let written = genai_telemetry::withhold_content(self.model.complete(
            &chosen.model,
            SYSTEM_PROMPT,
            &input,
            usage,
        ))
        .await?;
        let text = clean_reply(&written, request.current_draft.is_some())
            .ok_or(WriteReplyError::Refused)?;
        span.record("reply_chars", text.chars().count());
        Ok(WriteReplyResponse {
            text,
            model: chosen.model,
            billable: chosen.billable,
        })
    }

    /// The person's chosen model while their plan offers it, billed; the free
    /// model otherwise, never billed. A plan that can't be read counts as free:
    /// a draft is never billed without knowing the plan includes the model.
    pub(crate) async fn choose(
        &self,
        owner: &MacroUserIdStr<'static>,
        requested: Option<&str>,
    ) -> ChosenModel {
        let free = ChosenModel {
            model: self.catalog.free.to_owned(),
            billable: false,
        };
        let Some(requested) = requested.map(self.catalog.current) else {
            return free;
        };
        if requested == self.catalog.free || !self.catalog.offered.contains(&requested) {
            return free;
        }
        match self.plans.paid(owner).await {
            Ok(true) => ChosenModel {
                model: requested.to_owned(),
                billable: true,
            },
            Ok(false) => free,
            Err(error) => {
                tracing::warn!(error = %error, "could not read the plan; drafting on the free model");
                free
            }
        }
    }
}

fn validate(request: &WriteReplyRequest) -> Result<(), WriteReplyError> {
    let too_long = |text: &str, limit: usize| text.chars().count() > limit;
    let invalid = request
        .instruction
        .as_deref()
        .is_some_and(|s| too_long(s, 4_000))
        || request
            .current_draft
            .as_deref()
            .is_some_and(|s| too_long(s, 40_000))
        || request.messages.is_empty()
        || request.messages.len() > MAX_THREAD_MESSAGES
        || request.messages.iter().any(|message| {
            too_long(&message.text, MAX_MESSAGE_CHARS)
                || message
                    .from_name
                    .as_deref()
                    .is_some_and(|name| too_long(name, MAX_LINE_CHARS))
        })
        || request
            .subject
            .as_deref()
            .is_some_and(|subject| too_long(subject, MAX_LINE_CHARS));
    if invalid {
        return Err(WriteReplyError::InvalidRequest);
    }
    Ok(())
}

/// The thread as the model reads it: numbered messages, oldest first, each
/// marked with who wrote it and when, the last one marked as the one to answer.
pub(crate) fn model_input(request: &WriteReplyRequest) -> String {
    let mut input = String::new();
    if let Some(subject) = request.subject.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(input, "Subject: {}\n", subject.trim());
    }
    let last = request.messages.len().saturating_sub(1);
    for (index, message) in request.messages.iter().enumerate() {
        let author = match (message.from_owner, message.from_name.as_deref()) {
            (true, Some(name)) => format!("{name} (the person)"),
            (true, None) => "the person".to_owned(),
            (false, Some(name)) => name.to_owned(),
            (false, None) => "someone else".to_owned(),
        };
        let marker = if index == last {
            " (the message to answer)"
        } else {
            ""
        };
        let _ = writeln!(
            input,
            "Message {} from {author}, written {}{marker}:\n{}\n",
            index + 1,
            message.written_on,
            message.text.trim()
        );
    }
    if let Some(draft) = &request.current_draft {
        let _ = writeln!(
            input,
            "Current draft to rewrite (the person's own text):\n{draft}\n"
        );
    }
    if let Some(instruction) = request
        .instruction
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        let _ = writeln!(input, "The person's instruction:\n{instruction}");
    }
    input
}

/// The reply body: trimmed, without a code fence or subject line a model may
/// wrap it in, and cut at a line break when it runs on. `None` when nothing
/// is left.
pub(crate) fn clean_reply(written: &str, rewriting: bool) -> Option<String> {
    let mut text = written.trim();
    if let Some(inner) = text
        .strip_prefix("```")
        .and_then(|rest| rest.split_once('\n'))
        .and_then(|(_, body)| body.trim_end().strip_suffix("```"))
    {
        text = inner.trim();
    }
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    if first.trim_start().to_lowercase().starts_with("subject:") {
        text = rest.trim();
    }
    if text.is_empty() {
        return None;
    }
    if rewriting {
        return (text.chars().count() <= MAX_REWRITE_CHARS).then(|| text.to_owned());
    }
    if text.chars().count() <= MAX_REPLY_CHARS {
        return Some(text.to_owned());
    }
    let cut: String = text.chars().take(MAX_REPLY_CHARS).collect();
    let end = cut.rfind('\n').unwrap_or(cut.len());
    Some(cut[..end].trim_end().to_owned())
}
