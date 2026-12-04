//! [`CaptchaSolver`] over CapSolver's `createTask` / `getTaskResult`
//! (<https://docs.capsolver.com/en/guide/api-createtask/>). The key travels
//! in the JSON body as `clientKey`; only the fields the task type documents
//! are sent, never cookies. Only a task through the agent's exit carries a
//! proxy (the agent's own pool session, as the separate `proxy*` fields of
//! <https://docs.capsolver.com/en/guide/api-how-to-use-proxy/>) and the
//! agent's browser user agent as `userAgent`, which the reCAPTCHA task pages
//! no longer list as an input (the vendor may ignore it).
//! Those credentials exist only in the request body: never in a span, a log
//! or a `Debug`.

use std::time::Duration;

use std::future::Future;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tracing::{Instrument, Span, field::Empty};

use team_agents::domain::browser_network::ProxyScheme;

use super::recognitions::{ReadAnswer, Recognition, RecognitionAnswer, RecognitionTask};
use super::solves::{
    AgentExit, CaptchaSolver, CaptchaTask, CaptchaToken, Challenge, Created, Polled, Solution,
    SolverError, TaskId, VendorErrorKind,
};

#[cfg(test)]
mod test;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// One call; polling is bounded by the gateway's own deadline.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Largest response read; a token or recognition response is a few
/// kilobytes.
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

/// CapSolver's account key; its `Debug` never shows it.
struct ClientKey(String);

impl std::fmt::Debug for ClientKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ClientKey(..)")
    }
}

/// CapSolver's task API.
#[derive(Debug)]
pub(crate) struct Capsolver {
    client: reqwest::Client,
    base_url: String,
    key: ClientKey,
}

impl Capsolver {
    pub(crate) fn new(key: &str, base_url: &str) -> Result<Self, reqwest::Error> {
        Ok(Self {
            // The body carries `clientKey`; a redirect must not resend it.
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(CONNECT_TIMEOUT)
                .timeout(REQUEST_TIMEOUT)
                .build()?,
            base_url: base_url.trim_end_matches('/').to_owned(),
            key: ClientKey(key.to_owned()),
        })
    }

    /// One call, recorded on `span`: its HTTP status and CapSolver's error
    /// id and code. Never its body, which carries the key and the page.
    async fn call<Body: Serialize>(
        &self,
        method: &'static str,
        body: &Body,
        span: &Span,
    ) -> Result<WireResponse, SolverError> {
        // No traceparent: our trace ids don't go to a vendor.
        let response = self
            .client
            .post(format!("{}/{method}", self.base_url))
            .json(body)
            .send()
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, method, "capsolver request failed"))
            .map_err(|_| SolverError::Vendor(VendorErrorKind::Unavailable))?;

        // Vendor errors come back as 400/401 with the same body shape, so an
        // error body decides; any other body on a failed status is an error.
        let status = response.status();
        span.record("http.response.status_code", status.as_u16());
        let bytes = read_limited(response).await?;
        let wire: WireResponse = serde_json::from_slice(&bytes).map_err(|_| {
            tracing::warn!(
                method,
                status = status.as_u16(),
                "unreadable capsolver response"
            );
            SolverError::Vendor(VendorErrorKind::Unavailable)
        })?;

        span.record("capsolver.error_id", wire.error_id);
        if wire.error_id != 0 {
            let code = wire.error_code.as_deref().unwrap_or_default();
            span.record("capsolver.error_code", known_error_code(code));
            // The code is CapSolver's fixed vocabulary; its description is
            // free text and stays out of logs.
            tracing::warn!(method, error_code = code, "capsolver refused a call");
            return Err(error_for_code(code));
        }
        if !status.is_success() {
            tracing::warn!(
                method,
                status = status.as_u16(),
                "capsolver call failed without an error code"
            );
            return Err(SolverError::Vendor(VendorErrorKind::Unavailable));
        }
        Ok(wire)
    }
}

/// The body, refused as soon as it passes [`MAX_RESPONSE_BYTES`].
async fn read_limited(response: reqwest::Response) -> Result<Vec<u8>, SolverError> {
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| SolverError::Vendor(VendorErrorKind::Unavailable))?;
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            tracing::warn!("capsolver response is over the size limit");
            return Err(SolverError::Vendor(VendorErrorKind::Unavailable));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A child span for one vendor call, so a slow solve shows whether the time
/// went to CapSolver's queue (the waits between polls) or to the calls.
/// Only the task id, CapSolver's status and error code, and the HTTP status
/// are recorded: never the key, the token, the image or the page.
macro_rules! vendor_call_span {
    ($name:literal) => {
        tracing::info_span!(
            $name,
            otel.kind = "client",
            captcha.task_id = Empty,
            capsolver.status = Empty,
            capsolver.error_id = Empty,
            capsolver.error_code = Empty,
            http.response.status_code = Empty,
            otel.status_code = Empty,
        )
    };
}

/// Runs one vendor call in `span`, marking the span failed when the call or
/// its answer is.
async fn in_span<Answer>(
    span: Span,
    call: impl Future<Output = Result<Answer, SolverError>>,
) -> Result<Answer, SolverError> {
    call.instrument(span.clone()).await.inspect_err(|_| {
        span.record("otel.status_code", "ERROR");
    })
}

impl CaptchaSolver for Capsolver {
    async fn create_task(&self, task: &CaptchaTask) -> Result<Created, SolverError> {
        let span = vendor_call_span!("capsolver.create_task");
        let body = CreateTask {
            client_key: &self.key.0,
            task: WireTask::from(task),
        };
        in_span(span.clone(), async {
            let wire = self.call("createTask", &body, &span).await?;
            span.record("capsolver.status", status_name(wire.status.as_deref()));
            let task_id = wire
                .task_id
                .map(TaskId::new)
                .ok_or(SolverError::Vendor(VendorErrorKind::Unavailable))?;
            span.record("captcha.task_id", task_id.as_str());
            match wire.status.as_deref() {
                Some("ready") => Ok(Created::Ready(task_id, solution(wire.solution)?)),
                _ => Ok(Created::Pending(task_id)),
            }
        })
        .await
    }

    async fn task_result(&self, task_id: &TaskId) -> Result<Polled, SolverError> {
        let span = vendor_call_span!("capsolver.get_task_result");
        span.record("captcha.task_id", task_id.as_str());
        let body = GetTaskResult {
            client_key: &self.key.0,
            task_id: task_id.as_str(),
        };
        in_span(span.clone(), async {
            let wire = self.call("getTaskResult", &body, &span).await?;
            span.record("capsolver.status", status_name(wire.status.as_deref()));
            match wire.status.as_deref() {
                Some("ready") => Ok(Polled::Ready(solution(wire.solution)?)),
                Some("failed") => Err(SolverError::Unsolvable),
                _ => Ok(Polled::Pending),
            }
        })
        .await
    }

    async fn create_recognition(
        &self,
        task: &RecognitionTask,
    ) -> Result<Created<ReadAnswer>, SolverError> {
        let span = vendor_call_span!("capsolver.create_task");
        let body = CreateTask {
            client_key: &self.key.0,
            task: WireRecognition::from(task),
        };
        in_span(span.clone(), async {
            let wire = self.call("createTask", &body, &span).await?;
            span.record("capsolver.status", status_name(wire.status.as_deref()));
            let task_id = wire
                .task_id
                .map(TaskId::new)
                .ok_or(SolverError::Vendor(VendorErrorKind::Unavailable))?;
            span.record("captcha.task_id", task_id.as_str());
            match wire.status.as_deref() {
                Some("ready") => Ok(Created::Ready(task_id, answer(task, wire.solution))),
                Some("failed") => Err(SolverError::Unsolvable),
                _ => Ok(Created::Pending(task_id)),
            }
        })
        .await
    }

    async fn recognition_result(
        &self,
        task: &RecognitionTask,
        task_id: &TaskId,
    ) -> Result<Polled<ReadAnswer>, SolverError> {
        let span = vendor_call_span!("capsolver.get_task_result");
        span.record("captcha.task_id", task_id.as_str());
        let body = GetTaskResult {
            client_key: &self.key.0,
            task_id: task_id.as_str(),
        };
        in_span(span.clone(), async {
            let wire = self.call("getTaskResult", &body, &span).await?;
            span.record("capsolver.status", status_name(wire.status.as_deref()));
            match wire.status.as_deref() {
                Some("ready") => Ok(Polled::Ready(answer(task, wire.solution))),
                Some("failed") => Err(SolverError::Unsolvable),
                _ => Ok(Polled::Pending),
            }
        })
        .await
    }
}

/// CapSolver's task status as one of its documented values; anything else
/// is `other`, so the span never carries free text from the vendor.
fn status_name(status: Option<&str>) -> &'static str {
    match status {
        Some("idle") => "idle",
        Some("processing") => "processing",
        Some("ready") => "ready",
        Some("failed") => "failed",
        None => "none",
        Some(_) => "other",
    }
}

/// A CapSolver error code as one of its documented values; anything else is
/// `other`, so the span never carries free text from the vendor.
fn known_error_code(code: &str) -> &'static str {
    match code {
        "ERROR_CAPTCHA_UNSOLVABLE" => "ERROR_CAPTCHA_UNSOLVABLE",
        "ERROR_TASK_TIMEOUT" => "ERROR_TASK_TIMEOUT",
        "ERROR_RATE_LIMIT" => "ERROR_RATE_LIMIT",
        "ERROR_ZERO_BALANCE" => "ERROR_ZERO_BALANCE",
        "ERROR_SETTLEMENT_FAILED" => "ERROR_SETTLEMENT_FAILED",
        "ERROR_KEY_DENIED_ACCESS" => "ERROR_KEY_DENIED_ACCESS",
        "ERROR_KEY_TEMP_BLOCKED" => "ERROR_KEY_TEMP_BLOCKED",
        "ERROR_IP_BANNED" => "ERROR_IP_BANNED",
        "ERROR_INVALID_TASK_DATA" => "ERROR_INVALID_TASK_DATA",
        "ERROR_BAD_REQUEST" => "ERROR_BAD_REQUEST",
        "ERROR_TASKID_INVALID" => "ERROR_TASKID_INVALID",
        "ERROR_TASK_NOT_SUPPORTED" => "ERROR_TASK_NOT_SUPPORTED",
        "ERROR_SERVICE_UNAVALIABLE" => "ERROR_SERVICE_UNAVALIABLE",
        _ => "other",
    }
}

/// A recognition's `solution`, read as its task's kind: tiles from
/// `objects`, or from `hasObject` for a single image (`[0]` or `[]`); a
/// module's `distance`, `angle` or `box`; or `text`.
fn answer(
    task: &RecognitionTask,
    solution: Option<serde_json::Value>,
) -> Result<RecognitionAnswer, SolverError> {
    let unreadable = || {
        tracing::warn!("unreadable capsolver recognition");
        SolverError::Vendor(VendorErrorKind::Unavailable)
    };
    let solution = solution.ok_or_else(unreadable)?;
    match task.recognition {
        Recognition::RecaptchaTiles { .. } => {
            let wire: WireTiles = serde_json::from_value(solution).map_err(|_| unreadable())?;
            let tiles = match (wire.objects, wire.has_object) {
                (Some(objects), _) => objects,
                (None, Some(true)) => vec![0],
                (None, Some(false)) => Vec::new(),
                (None, None) => return Err(unreadable()),
            };
            Ok(RecognitionAnswer::RecaptchaTiles { tiles })
        }
        Recognition::Vision { .. } => {
            let wire: WireVision = serde_json::from_value(solution).map_err(|_| unreadable())?;
            Ok(RecognitionAnswer::Vision {
                distance: wire.distance,
                angle: wire.angle,
                bounding_box: wire.bounding_box,
            })
        }
        Recognition::ImageToText { .. } => {
            let wire: WireText = serde_json::from_value(solution).map_err(|_| unreadable())?;
            Ok(RecognitionAnswer::ImageToText { text: wire.text })
        }
    }
}

/// What a CapSolver error code means for the caller
/// (<https://docs.capsolver.com/en/guide/api-error/>).
fn error_for_code(code: &str) -> SolverError {
    match code {
        "ERROR_CAPTCHA_UNSOLVABLE" => SolverError::Unsolvable,
        "ERROR_TASK_TIMEOUT" => SolverError::TimedOut,
        "ERROR_RATE_LIMIT" => SolverError::Vendor(VendorErrorKind::RateLimited),
        "ERROR_ZERO_BALANCE" | "ERROR_SETTLEMENT_FAILED" => {
            SolverError::Vendor(VendorErrorKind::OutOfBalance)
        }
        "ERROR_KEY_DENIED_ACCESS" | "ERROR_KEY_TEMP_BLOCKED" | "ERROR_IP_BANNED" => {
            SolverError::Vendor(VendorErrorKind::KeyBlocked)
        }
        "ERROR_INVALID_TASK_DATA" | "ERROR_BAD_REQUEST" | "ERROR_TASKID_INVALID" => {
            SolverError::Vendor(VendorErrorKind::InvalidTask)
        }
        "ERROR_TASK_NOT_SUPPORTED" => SolverError::Vendor(VendorErrorKind::Unsupported),
        // ERROR_SERVICE_UNAVALIABLE (sic) and anything new.
        _ => SolverError::Vendor(VendorErrorKind::Unavailable),
    }
}

fn solution(wire: Option<serde_json::Value>) -> Result<Solution, SolverError> {
    let wire: WireSolution = wire
        .and_then(|wire| serde_json::from_value(wire).ok())
        .ok_or(SolverError::Vendor(VendorErrorKind::Unavailable))?;
    // reCAPTCHA answers `gRecaptchaResponse`, Turnstile `token`.
    let token = wire
        .g_recaptcha_response
        .or(wire.token)
        .filter(|token| !token.is_empty())
        .ok_or(SolverError::Vendor(VendorErrorKind::Unavailable))?;
    Ok(Solution {
        token: CaptchaToken::new(token),
        user_agent: wire.user_agent,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateTask<'a, Task> {
    client_key: &'a str,
    task: Task,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GetTaskResult<'a> {
    client_key: &'a str,
    task_id: &'a str,
}

#[derive(Serialize)]
struct EnterprisePayload<'a> {
    s: &'a str,
}

#[derive(Serialize)]
struct TurnstileMetadata<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cdata: Option<&'a str>,
}

/// A task object with only the fields its type documents.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireTask<'a> {
    #[serde(rename = "type")]
    task_type: &'static str,
    #[serde(rename = "websiteURL")]
    website_url: &'a str,
    website_key: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_invisible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_action: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recaptcha_data_s_value: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enterprise_payload: Option<EnterprisePayload<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<TurnstileMetadata<'a>>,
    #[serde(flatten)]
    proxy: Option<WireProxy<'a>>,
}

/// The agent's exit, in CapSolver's separate proxy fields: a username or
/// password with `:` or `@` in it can't break them as it could the one
/// `proxy` string.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireProxy<'a> {
    proxy_type: &'static str,
    proxy_address: &'a str,
    proxy_port: u16,
    proxy_login: &'a str,
    proxy_password: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_agent: Option<&'a str>,
}

impl<'a> From<&'a AgentExit> for WireProxy<'a> {
    fn from(exit: &'a AgentExit) -> Self {
        let upstream = &exit.upstream;
        Self {
            proxy_type: match upstream.scheme {
                ProxyScheme::Http => "http",
                ProxyScheme::Https => "https",
                ProxyScheme::Socks5 => "socks5",
            },
            proxy_address: upstream.host.as_str(),
            proxy_port: upstream.port.get(),
            proxy_login: upstream.username.expose(),
            proxy_password: upstream.password.expose(),
            user_agent: exit.user_agent.as_deref(),
        }
    }
}

impl<'a> From<&'a CaptchaTask> for WireTask<'a> {
    fn from(task: &'a CaptchaTask) -> Self {
        let task_type = task.task_type.into();
        let proxy = task.exit.as_ref().map(WireProxy::from);
        match &task.challenge {
            Challenge::RecaptchaV2 {
                page_url,
                site_key,
                invisible,
                enterprise,
                data_s,
                action,
            } => {
                let data_s = data_s.as_deref();
                Self {
                    task_type,
                    website_url: page_url,
                    website_key: site_key,
                    is_invisible: *invisible,
                    page_action: action.as_deref(),
                    recaptcha_data_s_value: data_s.filter(|_| !enterprise),
                    enterprise_payload: data_s
                        .filter(|_| *enterprise)
                        .map(|s| EnterprisePayload { s }),
                    metadata: None,
                    proxy,
                }
            }
            Challenge::RecaptchaV3 {
                page_url,
                site_key,
                action,
                ..
            } => Self {
                task_type,
                website_url: page_url,
                website_key: site_key,
                is_invisible: false,
                page_action: action.as_deref(),
                recaptcha_data_s_value: None,
                enterprise_payload: None,
                metadata: None,
                proxy,
            },
            Challenge::Turnstile {
                page_url,
                site_key,
                action,
                cdata,
            } => Self {
                task_type,
                website_url: page_url,
                website_key: site_key,
                is_invisible: false,
                page_action: None,
                recaptcha_data_s_value: None,
                enterprise_payload: None,
                metadata: (action.is_some() || cdata.is_some()).then_some(TurnstileMetadata {
                    action: action.as_deref(),
                    cdata: cdata.as_deref(),
                }),
                proxy,
            },
        }
    }
}

/// A recognition task: its image (`body` for image-to-text, as CapSolver
/// names it) and only the fields its type documents. The page goes as
/// `websiteURL`, which CapSolver says helps it read the image.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireRecognition<'a> {
    #[serde(rename = "type")]
    task_type: &'static str,
    #[serde(rename = "websiteURL")]
    website_url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_background: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    module: Option<&'a str>,
}

impl<'a> From<&'a RecognitionTask> for WireRecognition<'a> {
    fn from(task: &'a RecognitionTask) -> Self {
        let task_type = task.kind.task_type();
        let website_url = task.page_url.as_str();
        match &task.recognition {
            Recognition::RecaptchaTiles {
                image, question, ..
            } => Self {
                task_type,
                website_url,
                image: Some(image.as_str()),
                image_background: None,
                body: None,
                question: Some(question.as_str()),
                module: None,
            },
            Recognition::Vision {
                module,
                image,
                image_background,
                question,
            } => Self {
                task_type,
                website_url,
                image: Some(image.as_str()),
                image_background: image_background.as_deref(),
                body: None,
                question: question.as_deref(),
                module: Some(module.as_str()),
            },
            Recognition::ImageToText { image, module } => Self {
                task_type,
                website_url,
                image: None,
                image_background: None,
                body: Some(image.as_str()),
                question: None,
                module: module.as_deref(),
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireResponse {
    #[serde(default)]
    error_id: u8,
    error_code: Option<String>,
    status: Option<String>,
    task_id: Option<String>,
    /// A token task's [`WireSolution`], or a recognition's answer.
    solution: Option<serde_json::Value>,
}

/// `ReCaptchaV2Classification`'s answer: `objects` for a grid, `hasObject`
/// for one image.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireTiles {
    objects: Option<Vec<u8>>,
    has_object: Option<bool>,
}

#[derive(Deserialize)]
struct WireVision {
    distance: Option<f64>,
    angle: Option<f64>,
    #[serde(rename = "box")]
    bounding_box: Option<Vec<f64>>,
}

#[derive(Deserialize)]
struct WireText {
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireSolution {
    g_recaptcha_response: Option<String>,
    token: Option<String>,
    user_agent: Option<String>,
}
