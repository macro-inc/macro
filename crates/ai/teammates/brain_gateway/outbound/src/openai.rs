//! OpenAI's Responses API, on Macro's key.

use std::time::Duration;

use reqwest::header::{self, HeaderMap, HeaderValue};

use brain_gateway_core::STREAM_IDLE_TIMEOUT;
use brain_gateway_core::models::{BrainModel, Provider};
use brain_gateway_core::ports::{ProviderCall, ProviderWire, WireError, WireResponse};
use brain_gateway_core::request::Operation;

/// OpenAI's API root in every environment: there is no local double.
pub const OPENAI_API_URL: &str = "https://api.openai.com";
const RESPONSES_PATH: &str = "/v1/responses";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// OpenAI's request id header.
const REQUEST_ID: &str = "x-request-id";

/// Forwards to OpenAI with Macro's key.
pub struct OpenaiWire {
    client: reqwest::Client,
    base_url: String,
    authorization: HeaderValue,
}

/// The adapter could not be built.
#[derive(Debug, thiserror::Error)]
pub enum OpenaiWireError {
    /// The key is empty or not a header value.
    #[error("the OpenAI key is empty or malformed")]
    Key,
    /// The HTTP client could not be built.
    #[error("the HTTP client could not be built: {0}")]
    Client(#[from] reqwest::Error),
}

impl OpenaiWire {
    /// An adapter for `base_url` (OpenAI's root, or a test double's) with
    /// Macro's `api_key`.
    pub fn new(base_url: &str, api_key: &str) -> Result<Self, OpenaiWireError> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(OpenaiWireError::Key);
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {api_key}"))
            .map_err(|_| OpenaiWireError::Key)?;
        authorization.set_sensitive(true);
        Ok(Self {
            // No total timeout: a stream lasts as long as the model writes.
            // Each read, the wait for the head among them, gets as long as
            // a stream may stay quiet.
            client: reqwest::Client::builder()
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STREAM_IDLE_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.trim_end_matches('/').to_owned(),
            authorization,
        })
    }
}

impl ProviderWire for OpenaiWire {
    fn provider(&self) -> Provider {
        Provider::Openai
    }

    fn serves(&self, model: BrainModel) -> bool {
        model.provider() == Provider::Openai
    }

    async fn forward(&self, call: ProviderCall) -> Result<WireResponse, WireError> {
        let path = match call.operation {
            Operation::Responses => RESPONSES_PATH,
            Operation::GenerateContent | Operation::StreamGenerateContent => {
                return Err(WireError(rootcause::report!(
                    "OpenAI does not serve Gemini's API"
                )));
            }
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, self.authorization.clone());
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        // No traceparent: our trace ids don't go to a vendor.
        let response = self
            .client
            .post(format!("{}{path}", self.base_url))
            .headers(headers)
            .body(call.body)
            .send()
            .await
            .map_err(|error| WireError(rootcause::Report::new(error).into_dynamic()))?;
        Ok(super::wire_response(response, REQUEST_ID))
    }
}
