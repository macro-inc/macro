//! Draft reply's adapters: the agent harness writes the reply text, and
//! `enable-email-draft-reply` decides who has the feature.
use crate::config::Environment;
use email_core::draft_reply::{
    DraftReplyRollout, ReplyRequest, ReplyWriteError, ReplyWriter, WrittenReply,
};
use feature_flags_core::FeatureFlags;
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use macro_authorization_inbound::{INTERNAL_API_KEY_HEADER, INTERNAL_MACRO_USER_ID_HEADER};
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{Client, StatusCode, Url, header::HeaderValue};
use std::time::Duration;
use upstream_error::{UpstreamError, UpstreamFailure};

#[cfg(test)]
mod test;

/// The PostHog flag the web app gates Draft reply with too.
pub const DRAFT_REPLY_FLAG: &str = "enable-email-draft-reply";
/// The harness's internal reply route, under its service URL.
const ROUTE: &str = "email_reply/draft";
/// One completion over a thread; past this the person sees a timeout. The
/// writer stops a write at 25 s (`email_reply_writer_core::MODEL_DEADLINE`), so
/// it answers first and nothing is written after this gives up.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// The harness's JSON body, as `email_reply_writer` reads it.
#[derive(serde::Serialize)]
struct WriteReplyBody<'a> {
    thread_id: uuid::Uuid,
    subject: Option<&'a str>,
    messages: &'a [email_core::draft_reply::ReplyContextMessage],
    model: Option<&'a str>,
    trigger: email_core::draft_reply::DraftReplyTrigger,
    #[serde(flatten)]
    input: &'a email_core::draft_reply::DraftReplyInput,
}

#[derive(serde::Deserialize)]
struct WrittenBody {
    text: String,
    model: String,
}

#[derive(serde::Deserialize)]
struct RefusalBody {
    error: String,
    code: String,
}

/// Asks the agent harness for reply text, acting as the thread's owner.
pub struct HarnessReplyWriter {
    client: Client,
    url: Url,
    key: HeaderValue,
}

impl HarnessReplyWriter {
    /// Call the harness at `base` with the internal `key`. No retries or
    /// redirects: repeating a request can repeat provider usage.
    pub fn new(base: &str, key: &str) -> anyhow::Result<Self> {
        let url = Url::parse(&format!("{}/{ROUTE}", base.trim_end_matches('/')))?;
        let mut key = HeaderValue::from_str(key)?;
        key.set_sensitive(true);
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()?;
        Ok(Self { client, url, key })
    }
}

impl ReplyWriter for HarnessReplyWriter {
    async fn write(
        &self,
        owner: &MacroUserIdStr<'static>,
        request: &ReplyRequest,
    ) -> Result<WrittenReply, ReplyWriteError> {
        let body = WriteReplyBody {
            thread_id: request.thread_id,
            subject: request.subject.as_deref(),
            messages: &request.messages,
            model: request.model.as_ref().map(|model| model.as_str()),
            trigger: request.trigger,
            input: &request.input,
        };
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(self.url.clone())
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.key.clone())
            .header(INTERNAL_MACRO_USER_ID_HEADER, owner.as_ref())
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    ReplyWriteError::Timeout
                } else {
                    ReplyWriteError::Failed(rootcause::report!("the harness could not be reached"))
                }
            })?;
        let status = response.status();
        let body = response.bytes().await.map_err(|error| {
            if error.is_timeout() {
                ReplyWriteError::Timeout
            } else {
                ReplyWriteError::Failed(rootcause::report!("the harness's answer was cut off"))
            }
        })?;
        read_answer(status, Some(&body))
    }
}

/// The harness's answer as the domain reads it. Only codes and statuses are
/// kept from a failure: a body can quote the mail.
pub(crate) fn read_answer(
    status: StatusCode,
    body: Option<&[u8]>,
) -> Result<WrittenReply, ReplyWriteError> {
    let body = body.unwrap_or_default();
    match status {
        StatusCode::OK => {
            let written: WrittenBody = serde_json::from_slice(body).map_err(|_| {
                ReplyWriteError::Failed(rootcause::report!(
                    "the harness answered an unreadable reply"
                ))
            })?;
            Ok(WrittenReply {
                text: written.text,
                model: written.model,
            })
        }
        StatusCode::PAYMENT_REQUIRED => {
            let refusal: RefusalBody = serde_json::from_slice(body).map_err(|_| {
                ReplyWriteError::Failed(rootcause::report!(
                    "the harness answered 402 without a code"
                ))
            })?;
            Err(ReplyWriteError::UsageLimit {
                code: refusal.code,
                message: refusal.error,
            })
        }
        StatusCode::SERVICE_UNAVAILABLE => Err(ReplyWriteError::BillingUnavailable),
        StatusCode::UNPROCESSABLE_ENTITY => Err(ReplyWriteError::Refused),
        StatusCode::GATEWAY_TIMEOUT => Err(ReplyWriteError::Timeout),
        // The harness's model call failed.
        StatusCode::BAD_GATEWAY => Err(ReplyWriteError::Upstream(UpstreamError {
            service: "The AI model",
            failure: UpstreamFailure::Unavailable,
        })),
        status => Err(ReplyWriteError::Failed(rootcause::report!(
            "the harness answered {status}"
        ))),
    }
}

/// `enable-email-draft-reply` for one person. A local stack has it on for
/// everyone, as the web app's dev builds do. A deployment asks PostHog, and a
/// failed evaluation or a missing key is off.
pub struct FlagDraftReplyRollout {
    flags: Option<PostHogFeatureFlags>,
    environment: Environment,
}

impl FlagDraftReplyRollout {
    /// Read the flag with `flags`, in `environment`.
    pub fn new(flags: Option<PostHogFeatureFlags>, environment: Environment) -> Self {
        Self { flags, environment }
    }
}

impl DraftReplyRollout for FlagDraftReplyRollout {
    async fn enabled(&self, user: &MacroUserIdStr<'_>) -> bool {
        if matches!(self.environment, Environment::Local) {
            return true;
        }
        let Some(flags) = &self.flags else {
            return false;
        };
        flags
            .load(user)
            .await
            .inspect_err(|error| {
                tracing::warn!(?error, "draft reply flag unavailable; leaving it off");
            })
            .unwrap_or_default()
            .is_enabled(DRAFT_REPLY_FLAG)
    }
}
