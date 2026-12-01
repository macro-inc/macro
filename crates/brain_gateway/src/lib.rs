//! Agent teammates' brains on Macro credits, for providers other than
//! Anthropic: `/brain/openai/*` (OpenAI Responses) and `/brain/google/*`
//! (Gemini).
//!
//! A teammate's brain (Pi, in `@macro-inc/teammate`) calls these routes
//! through its relay with the agent's own Macro API key. The gateway checks
//! the agent ([`domain::ports::BrainCallers`]: key, rollout, admission, held
//! while a person drives its computer), holds the request to a closed model
//! allowlist and a reviewed set of request fields
//! ([`domain::request`]), hands the agent's screen notices to its main loop
//! ([`domain::notices`]), forwards the request with Macro's key
//! ([`domain::ports::ProviderWire`]), and streams the answer back unchanged
//! while its usage is read with `crates/agent`'s metering parser and
//! billed to the agent's creator, kept per agent ([`domain::metering`]). A caller that hangs
//! up mid-stream does not stop the read: the rest is drained so its usage
//! is still recorded.
//!
//! Layout: `domain` holds the policy and the flow and knows no transport;
//! `inbound::axum_router` is the HTTP surface; `outbound` holds one
//! provider adapter each.

#![deny(missing_docs)]

pub mod domain;
pub mod inbound;
pub mod outbound;
