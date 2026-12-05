#![deny(missing_docs)]
//! Agent teammates' brains on Macro credits, for providers other than
//! Anthropic: `/brain/openai/*` (OpenAI Responses) and `/brain/google/*`
//! (Gemini).
//!
//! A teammate's brain (Pi, in `@macro-inc/teammate`) calls these routes
//! through its relay with the agent's own Macro API key. The gateway checks
//! the agent ([`ports::BrainCallers`]: key, rollout, admission, held
//! while a person drives its computer), holds the request to a closed model
//! allowlist and a reviewed set of request fields
//! ([`request`]), hands the agent's screen notices to its main loop
//! ([`notices`]), forwards the request with Macro's key
//! ([`ports::ProviderWire`]), and streams the answer back unchanged
//! while its usage is read with `crates/ai/primitives/agent_loop`'s metering parser and
//! billed to the agent's creator, kept per agent ([`metering`]). A caller that hangs
//! up mid-stream does not stop the read: the rest is drained so its usage
//! is still recorded.
//!
//! The host composes this core with the HTTP routers and provider adapters.
//!
//! The gateway's policy and flow, free of any transport.

pub mod metering;
pub mod models;
pub mod notices;
pub mod ports;
pub mod rejection;
pub mod request;
pub mod service;
mod stream;

pub use stream::STREAM_IDLE_TIMEOUT;
