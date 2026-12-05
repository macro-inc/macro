//! Usage of a provider response that a proxy passes through unchanged.
//!
//! A gateway that forwards a caller's request to a provider and its answer
//! back reads the answer with the same parser [`super::MeteredHttpClient`]
//! meters Macro's own calls with, so both bill a provider's counters the
//! same way. Only usage, identity and stop facts are read; content never is.

use {
    ai_usage_core::financial::ProviderOutcome, ai_usage_core::financial::ProviderRequestId,
    ai_usage_core::financial::UnresolvedReason, ai_usage_core::financial::UsageEvidence,
};

use super::{Facts, SseDecoder, WireProtocol};

#[cfg(test)]
mod test;

/// What one passing response says about its usage, read as it streams by.
pub struct PassthroughUsage {
    facts: Facts,
    decoder: SseDecoder,
    /// A chunk failed to arrive: the answer is cut short.
    broken: bool,
}

impl PassthroughUsage {
    /// A reader for one response over `protocol`, whose request id header
    /// (`request-id`, `x-request-id` or `x-goog-request-id`) is `request_id`.
    pub fn new(protocol: WireProtocol, request_id: Option<&str>) -> Self {
        Self {
            facts: Facts::new(
                protocol,
                protocol == WireProtocol::ChatCompletions,
                request_id.and_then(|id| ProviderRequestId::new(id).ok()),
            ),
            decoder: SseDecoder::default(),
            broken: false,
        }
    }

    /// Read the next piece of a `text/event-stream` answer, split anywhere.
    pub fn observe_chunk(&mut self, chunk: &[u8]) {
        self.decoder.push(chunk, &mut self.facts);
    }

    /// Read a whole JSON answer.
    pub fn observe_body(&mut self, body: &[u8]) {
        self.facts.response(body);
    }

    /// The answer broke off before its end.
    pub fn broke(&mut self) {
        self.broken = true;
    }

    /// Whether the provider finished the answer: its terminal event (or a
    /// whole JSON body) came, it was not a failure, and nothing broke.
    pub fn finished(&self) -> bool {
        self.facts.terminal && !self.broken && self.facts.outcome == ProviderOutcome::Succeeded
    }

    /// How the call ended, as far as the answer shows.
    pub fn outcome(&self) -> ProviderOutcome {
        if self.facts.terminal && !self.broken {
            self.facts.outcome
        } else {
            ProviderOutcome::Unknown
        }
    }

    /// The provider's counters as disjoint billing dimensions, or why there
    /// are none. An answer cut short reports `Interrupted` unless its final
    /// counters already came.
    pub fn evidence(&self) -> UsageEvidence {
        if self.broken && !self.facts.terminal {
            return UsageEvidence::Missing(UnresolvedReason::Interrupted);
        }
        self.facts.evidence()
    }

    /// The provider's id for the call, from its headers or its answer.
    pub fn request_id(&self) -> Option<&ProviderRequestId> {
        self.facts.request_id.as_ref()
    }

    /// The tier or speed the provider says it served the call at.
    pub fn delivered_speed(&self) -> Option<&str> {
        self.facts.delivered_speed()
    }

    /// Why the provider stopped generating, in its own words.
    pub fn stop_reason(&self) -> Option<&str> {
        self.facts.stop_reason.as_deref()
    }
}
