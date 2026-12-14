//! Google's Gemini API, on Macro's paid keys.

use std::time::Duration;

use reqwest::header::{self, HeaderMap, HeaderValue};

use brain_gateway_core::STREAM_IDLE_TIMEOUT;
use brain_gateway_core::models::{BrainModel, Provider};
use brain_gateway_core::ports::{ProviderCall, ProviderWire, WireError, WireResponse};
use brain_gateway_core::request::Operation;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Google's request id header.
const REQUEST_ID: &str = "x-goog-request-id";
const API_KEY: &str = "x-goog-api-key";

/// Forwards to Gemini with Macro's keys: the shared key for Gemini 4
/// Hydrogen, and the dedicated Gemini 4 key for Neon when that catalog is
/// on.
pub struct GoogleWire {
    client: reqwest::Client,
    base_url: String,
    shared_key: HeaderValue,
    gemini_4: Option<Gemini4>,
}

/// Where Neon goes and the key it goes with.
struct Gemini4 {
    base_url: String,
    key: HeaderValue,
}

/// The adapter could not be built.
#[derive(Debug, thiserror::Error)]
pub enum GoogleWireError {
    /// A key is empty or not a header value.
    #[error("a Gemini key is empty or malformed")]
    Key,
    /// The HTTP client could not be built.
    #[error("the HTTP client could not be built: {0}")]
    Client(#[from] reqwest::Error),
}

fn key(value: &str) -> Result<HeaderValue, GoogleWireError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(GoogleWireError::Key);
    }
    let mut key = HeaderValue::from_str(value).map_err(|_| GoogleWireError::Key)?;
    key.set_sensitive(true);
    Ok(key)
}

impl GoogleWire {
    /// An adapter for `base_url` (`GoogleGenerativeAiApiUrl`, which a local
    /// stack points at `model_emulator`) with Macro's `shared_key` and, when
    /// the Gemini 4 catalog is on, its key and the host it may go to (Google's
    /// own, as the product's Gemini 4 client pins it).
    pub fn new(
        base_url: &str,
        shared_key: &str,
        gemini_4: Option<(&str, &str)>,
    ) -> Result<Self, GoogleWireError> {
        Ok(Self {
            // No total timeout: a stream lasts as long as the model writes.
            client: reqwest::Client::builder()
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STREAM_IDLE_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.trim_end_matches('/').to_owned(),
            shared_key: key(shared_key)?,
            gemini_4: gemini_4
                .map(|(base_url, gemini_4_key)| {
                    Ok::<_, GoogleWireError>(Gemini4 {
                        base_url: base_url.trim_end_matches('/').to_owned(),
                        key: key(gemini_4_key)?,
                    })
                })
                .transpose()?,
        })
    }

    /// The host and key that serve `model`, if any.
    fn route_for(&self, model: BrainModel) -> Option<(&str, &HeaderValue)> {
        match model {
            BrainModel::Gemini4Hydrogen => Some((&self.base_url, &self.shared_key)),
            BrainModel::Gemini4Neon => self
                .gemini_4
                .as_ref()
                .map(|gemini_4| (gemini_4.base_url.as_str(), &gemini_4.key)),
            BrainModel::Gpt63Astra
            | BrainModel::Gpt6Astra
            | BrainModel::Gpt62Sol
            | BrainModel::Gpt61Terra
            | BrainModel::Gpt6Luna => None,
        }
    }
}

impl ProviderWire for GoogleWire {
    fn provider(&self) -> Provider {
        Provider::Google
    }

    fn serves(&self, model: BrainModel) -> bool {
        self.route_for(model).is_some()
    }

    async fn forward(&self, call: ProviderCall) -> Result<WireResponse, WireError> {
        let (base_url, key) = self
            .route_for(call.model)
            .ok_or_else(|| WireError(rootcause::report!("no key serves this model")))?;
        let (method, query) = match call.operation {
            Operation::GenerateContent => ("generateContent", ""),
            Operation::StreamGenerateContent => ("streamGenerateContent", "?alt=sse"),
            Operation::Responses => {
                return Err(WireError(rootcause::report!(
                    "Gemini does not serve the Responses API"
                )));
            }
        };
        let mut headers = HeaderMap::new();
        headers.insert(API_KEY, key.clone());
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        // No traceparent: our trace ids don't go to a vendor.
        let response = self
            .client
            .post(format!(
                "{base_url}/v1beta/models/{}:{method}{query}",
                call.model.wire_id()
            ))
            .headers(headers)
            .body(call.body)
            .send()
            .await
            .map_err(|error| WireError(rootcause::Report::new(error).into_dynamic()))?;
        Ok(super::wire_response(response, REQUEST_ID))
    }
}
