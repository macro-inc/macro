//! What the gateway needs from its host: who is calling, the agent's screen
//! notices, and a provider to forward to.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use agent_wake::WakeId;
use bytes::Bytes;
use futures::stream::BoxStream;
use macro_user_id::user_id::MacroUserIdStr;

use super::models::{BrainCaller, BrainModel, Provider};
use super::request::Operation;

/// Why an agent may not call its brain now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerRefusal {
    /// No key, or not a live agent's.
    Unauthenticated,
    /// Agent teammates are off for it.
    Forbidden,
    /// Its payer is out of AI credits: `message` says why, as
    /// `ai_billing` puts it.
    OutOfAiCredits {
        /// The payer's refusal, for a person to read.
        message: &'static str,
    },
    /// A lookup failed.
    Unavailable,
    /// A person drives the agent's computer past the hold's bound: retry
    /// after `retry_after`.
    Held {
        /// How long the brain should wait.
        retry_after: Duration,
    },
}

/// Checks the agent behind a bearer key: the key, the agent teammates
/// rollout, admission to spend Macro credits, and the hold while a person
/// drives its computer.
pub trait BrainCallers: Send + Sync + 'static {
    /// The agent `key` belongs to, if it may call its brain now.
    fn authorize(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<BrainCaller, CallerRefusal>> + Send;
}

/// One pending screen notice, claimed for one request.
pub struct ClaimedNotice<Claim> {
    /// What to settle once the answer finished or didn't.
    pub claim: Claim,
    /// The notice as the agent reads it: a `<macro-runtime-notice>` frame.
    pub frame: String,
}

/// Screen take-over and hand-back notices waiting for an agent's next main
/// loop request. Each is claimed by one request at a time, delivered once a
/// finished answer was handed whole to the caller's connection, and given
/// back otherwise.
pub trait ScreenNotices: Send + Sync + 'static {
    /// What a claim holds until it is settled.
    type Claim: Send + 'static;

    /// Claim the agent's pending notices.
    fn claim(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<ClaimedNotice<Self::Claim>>, rootcause::Report>> + Send;

    /// The answer that carried `claims` finished: delete them.
    fn delivered(&self, claims: Vec<Self::Claim>) -> impl Future<Output = ()> + Send;

    /// The answer that carried `claims` did not finish: give them to the
    /// next request.
    fn returned(&self, claims: Vec<Self::Claim>) -> impl Future<Output = ()> + Send;
}

/// A host with no screens: never any notices.
pub struct NoScreenNotices;

impl ScreenNotices for NoScreenNotices {
    type Claim = ();

    async fn claim(
        &self,
        _agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ClaimedNotice<()>>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn delivered(&self, _claims: Vec<()>) {}

    async fn returned(&self, _claims: Vec<()>) {}
}

/// A request as it goes to the provider.
#[derive(Debug, Clone)]
pub struct ProviderCall {
    /// The model it runs on.
    pub model: BrainModel,
    /// The API operation.
    pub operation: Operation,
    /// The JSON body, already held to the gateway's policy.
    pub body: Bytes,
}

/// The provider could not be reached, or its answer broke.
#[derive(Debug, thiserror::Error)]
#[error("the provider could not be reached: {0:?}")]
pub struct WireError(pub rootcause::Report);

/// The provider's answer, as it arrives.
pub struct WireResponse {
    /// Its HTTP status.
    pub status: u16,
    /// Its `content-type`.
    pub content_type: Option<String>,
    /// Its request id header.
    pub request_id: Option<String>,
    /// Its `retry-after`.
    pub retry_after: Option<String>,
    /// Its body, chunk by chunk.
    pub body: BoxStream<'static, Result<Bytes, WireError>>,
}

/// A provider's API, called with Macro's key.
pub trait ProviderWire: Send + Sync + 'static {
    /// The provider it calls.
    fn provider(&self) -> Provider;

    /// Whether it is configured to serve `model`.
    fn serves(&self, model: BrainModel) -> bool;

    /// Send `call` and return the answer's head once it arrives.
    fn forward(
        &self,
        call: ProviderCall,
    ) -> impl Future<Output = Result<WireResponse, WireError>> + Send;
}

/// The ledger of a teammate's wakes, which a brain call names in
/// `agent_wake::WAKE_HEADER`: each call is stamped as it starts and again as
/// its answer ends, by the host's clock, so the runtime's finish finds the
/// wake. Object-safe, so one ledger serves every provider's gateway.
pub trait WakeStamps: Send + Sync + 'static {
    /// Record that `caller`'s `wake` is calling its brain now. Never fails
    /// the call: a failure is the host's to log.
    fn stamp(
        &self,
        wake: WakeId,
        caller: BrainCaller,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// A host that keeps no wakes.
pub struct NoWakeStamps;

impl WakeStamps for NoWakeStamps {
    fn stamp(
        &self,
        _wake: WakeId,
        _caller: BrainCaller,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(std::future::ready(()))
    }
}
