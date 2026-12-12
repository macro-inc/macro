//! HTTP adapter for the [`JevProvider`] port against System One decision
//! models: TypeSafe's hosted Jev and Cloudflare Workers AI's Clef.
//!
//! Both speak the same contract: every question goes out as a `noul`
//! (yes/no) question in one request whose `state` is the caller's JSON input.
//! Cloudflare wraps the answer in its API envelope (`{"result": ...}`).
//! The adapter never logs the input, the questions, or response bodies; of a
//! rejection it records only the provider's error code.

use std::{collections::HashMap, time::Duration};

use macro_env_var::maybe_env_var;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use jev_classifier_core::{Evaluation, JevError, JevProvider, Probability, YesNoQuestion};

#[cfg(test)]
mod test;

maybe_env_var! {
    /// TypeSafe API credential, injected as `TYPESAFE_API_KEY`. Hosts turn
    /// Jev-backed features off when it is unset.
    pub struct TypesafeApiKey;
}

const TYPESAFE_BASE_URL: &str = "https://api.typesafe.ai";
const TYPESAFE_MODEL: &str = "jev-latest";
const CLOUDFLARE_BASE_URL: &str = "https://api.cloudflare.com/client/v4";
/// Cloudflare's fast 9B decision model; the request names the variant too.
const CLEF_FLASH_MODEL: &str = "clef-flash";
/// Per-attempt deadline. System One models answer in well under a second
/// when healthy.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Waits before each retry of a timed-out, rate-limited, overloaded or
/// failed request. Rejections and malformed responses are not retried.
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(250), Duration::from_secs(1)];
/// TypeSafe's "overloaded" status.
const OVERLOADED: u16 = 529;
/// Longest provider error code recorded. Codes are identifiers; anything
/// longer is prose that could quote the request.
const MAX_ERROR_CODE_CHARS: usize = 64;

/// How a provider wraps its evaluation in the response body.
#[derive(Debug, Clone, Copy)]
enum Envelope {
    /// The body is the evaluation.
    Bare,
    /// The body is Cloudflare's `{"result": evaluation, ...}` envelope.
    Cloudflare,
}

/// Yes/no evaluation through a hosted System One decision model.
pub struct SystemOneJev {
    client: Client,
    endpoint: String,
    api_key: String,
    model: &'static str,
    provider: &'static str,
    envelope: Envelope,
}

impl SystemOneJev {
    /// TypeSafe's Jev; construct once at startup.
    pub fn typesafe(api_key: &str) -> Result<Self, SystemOneConfigError> {
        Self::typesafe_at(api_key, TYPESAFE_BASE_URL)
    }

    /// TypeSafe's Jev against another API base, e.g. a test server.
    pub fn typesafe_at(api_key: &str, base_url: &str) -> Result<Self, SystemOneConfigError> {
        Self::build(
            api_key,
            format!("{}/v1/systemone", base_url.trim_end_matches('/')),
            TYPESAFE_MODEL,
            "typesafe",
            Envelope::Bare,
        )
    }

    /// Cloudflare Workers AI's Clef Flash; construct once at startup.
    pub fn clef_flash(account_id: &str, api_token: &str) -> Result<Self, SystemOneConfigError> {
        Self::clef_flash_at(account_id, api_token, CLOUDFLARE_BASE_URL)
    }

    /// Clef Flash against another API base, e.g. a test server.
    pub fn clef_flash_at(
        account_id: &str,
        api_token: &str,
        base_url: &str,
    ) -> Result<Self, SystemOneConfigError> {
        let account_id = account_id.trim();
        if account_id.is_empty() {
            return Err(SystemOneConfigError::EmptyAccountId);
        }
        Self::build(
            api_token,
            format!(
                "{}/accounts/{account_id}/ai/run/@cf/cloudflare/{CLEF_FLASH_MODEL}",
                base_url.trim_end_matches('/')
            ),
            CLEF_FLASH_MODEL,
            "cloudflare",
            Envelope::Cloudflare,
        )
    }

    fn build(
        api_key: &str,
        endpoint: String,
        model: &'static str,
        provider: &'static str,
        envelope: Envelope,
    ) -> Result<Self, SystemOneConfigError> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(SystemOneConfigError::EmptyApiKey);
        }
        // Fail at startup on a base URL a request could never reach, such as
        // an override written without its scheme.
        let reachable = reqwest::Url::parse(&endpoint)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some());
        if !reachable {
            return Err(SystemOneConfigError::InvalidBaseUrl(endpoint));
        }
        Ok(Self {
            client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            endpoint,
            api_key: api_key.to_owned(),
            model,
            provider,
            envelope,
        })
    }

    async fn send(&self, request: &EvaluateRequest<'_>) -> Result<EvaluateResponse, JevError> {
        let span = tracing::Span::current();
        let response = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.api_key)
            .json(request)
            .send()
            .await
            .map_err(|error| {
                let kind = if error.is_timeout() {
                    "timeout"
                } else if error.is_connect() {
                    "connection"
                } else {
                    "http"
                };
                span.record("error.type", kind);
                tracing::warn!(kind, "System One request failed");
                JevError::Unavailable
            })?;
        let status = response.status();
        span.record("http.response.status_code", status.as_u16());
        if !status.is_success() {
            let error = status_error(status);
            span.record("error.type", status.as_str());
            let code = response
                .bytes()
                .await
                .ok()
                .and_then(|body| provider_error_code(&body));
            if let Some(code) = &code {
                span.record("jev.provider_error.code", code.as_str());
            }
            tracing::warn!(
                status = status.as_u16(),
                provider_error.code = code.as_deref(),
                "System One request failed"
            );
            return Err(error);
        }
        let body = match self.envelope {
            Envelope::Bare => response.json::<EvaluateResponse>().await,
            Envelope::Cloudflare => response
                .json::<CloudflareEnvelope>()
                .await
                .map(|envelope| envelope.result),
        };
        body.map_err(|error| {
            let kind = if error.is_timeout() {
                "timeout"
            } else {
                "invalid_response"
            };
            span.record("error.type", kind);
            tracing::warn!(kind, "System One response unusable");
            if error.is_timeout() {
                JevError::Unavailable
            } else {
                JevError::InvalidResponse
            }
        })
    }
}

/// Startup failures for [`SystemOneJev`] constructors.
#[derive(Debug, thiserror::Error)]
pub enum SystemOneConfigError {
    /// The credential contains no usable key.
    #[error("the System One API credential must not be empty")]
    EmptyApiKey,
    /// The Cloudflare account id is blank.
    #[error("CLOUDFLARE_ACCOUNT_ID must not be empty")]
    EmptyAccountId,
    /// The API base is not an absolute http(s) URL with a host.
    #[error("the System One endpoint {0} is not an absolute http(s) URL")]
    InvalidBaseUrl(String),
    /// The HTTP client could not be constructed.
    #[error(transparent)]
    HttpClient(#[from] reqwest::Error),
}

impl JevProvider for SystemOneJev {
    fn model_id(&self) -> &'static str {
        self.model
    }

    #[tracing::instrument(name = "jev.evaluate", skip_all, err, fields(
        otel.name = %format!("classify {}", self.model),
        otel.kind = "client",
        gen_ai.operation.name = "classify",
        gen_ai.provider.name = self.provider,
        gen_ai.request.model = self.model,
        gen_ai.response.model = tracing::field::Empty,
        gen_ai.usage.input_tokens = tracing::field::Empty,
        gen_ai.usage.output_tokens = tracing::field::Empty,
        jev.questions = questions.len(),
        jev.attempts = tracing::field::Empty,
        jev.request.bytes = tracing::field::Empty,
        jev.provider_error.code = tracing::field::Empty,
        http.response.status_code = tracing::field::Empty,
        error.type = tracing::field::Empty,
    ))]
    async fn evaluate(
        &self,
        input: &Value,
        questions: &[YesNoQuestion],
    ) -> Result<Evaluation, JevError> {
        let span = tracing::Span::current();
        let request = EvaluateRequest::new(self.model, input, questions);
        if let Ok(body) = serde_json::to_vec(&request) {
            span.record("jev.request.bytes", body.len());
        }
        let mut retries = RETRY_DELAYS.iter();
        let mut attempts = 1_u8;
        let response = loop {
            match self.send(&request).await {
                Err(JevError::Unavailable) => match retries.next() {
                    Some(delay) => {
                        tokio::time::sleep(*delay).await;
                        attempts += 1;
                    }
                    None => {
                        span.record("jev.attempts", attempts);
                        return Err(JevError::Unavailable);
                    }
                },
                result => {
                    span.record("jev.attempts", attempts);
                    break result?;
                }
            }
        };
        if let Some(model) = &response.model {
            span.record("gen_ai.response.model", model.as_str());
        }
        span.record("gen_ai.usage.input_tokens", response.usage.input_tokens);
        span.record("gen_ai.usage.output_tokens", response.usage.output_tokens);
        response.into_evaluation(questions.len()).inspect_err(|_| {
            span.record("error.type", "invalid_response");
            tracing::warn!(kind = "invalid_response", "System One answers unusable");
        })
    }
}

fn status_error(status: StatusCode) -> JevError {
    if status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::REQUEST_TIMEOUT
        || status.as_u16() == OVERLOADED
        || status.is_server_error()
    {
        JevError::Unavailable
    } else {
        JevError::Rejected
    }
}

/// The provider's error code from a rejection body, never its message, which
/// can quote the request. Reads Cloudflare's `{"errors": [{"code": ...}]}` and
/// the `{"error": {"code" | "type": ...}}` and top-level `code` / `type`
/// shapes. A code is a number or a short identifier; anything else is dropped.
fn provider_error_code(body: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let error = body
        .get("errors")
        .and_then(|errors| errors.get(0))
        .or_else(|| body.get("error"))
        .unwrap_or(&body);
    ["code", "type"]
        .iter()
        .filter_map(|key| error.get(key))
        .find_map(|code| match code {
            Value::Number(number) => Some(number.to_string()),
            Value::String(code) if is_identifier(code) => Some(code.clone()),
            _ => None,
        })
}

fn is_identifier(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= MAX_ERROR_CODE_CHARS
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn question_id(index: usize) -> String {
    format!("q{index}")
}

#[derive(Debug, Serialize)]
struct EvaluateRequest<'a> {
    model: &'static str,
    state: &'a Value,
    questions: HashMap<String, NoulQuestion<'a>>,
}

impl<'a> EvaluateRequest<'a> {
    fn new(model: &'static str, input: &'a Value, questions: &'a [YesNoQuestion]) -> Self {
        Self {
            model,
            state: input,
            questions: questions
                .iter()
                .enumerate()
                .map(|(index, question)| {
                    (
                        question_id(index),
                        NoulQuestion {
                            kind: "noul",
                            instructions: question.as_str(),
                        },
                    )
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
struct NoulQuestion<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    instructions: &'a str,
}

#[derive(Debug, Deserialize)]
struct CloudflareEnvelope {
    result: EvaluateResponse,
}

#[derive(Debug, Deserialize)]
struct EvaluateResponse {
    model: Option<String>,
    answers: HashMap<String, Answer>,
    usage: Usage,
}

impl EvaluateResponse {
    fn into_evaluation(mut self, questions: usize) -> Result<Evaluation, JevError> {
        let probabilities = (0..questions)
            .map(|index| match self.answers.remove(&question_id(index)) {
                Some(Answer::Noul { noul }) => Probability::new(noul),
                Some(Answer::Other) | None => None,
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(JevError::InvalidResponse)?;
        Ok(Evaluation {
            probabilities,
            input_tokens: self.usage.input_tokens,
            output_tokens: self.usage.output_tokens,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Answer {
    Noul {
        noul: f32,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
}
