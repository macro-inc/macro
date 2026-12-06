//! What the gateway's policy needs from outside, besides grants.

use std::future::Future;

use super::models::{ForwardBody, VendorUnreachable};

/// One request to a vendor's MCP server with a grant's token. Generic and
/// native async (CS-60): the adapter picks the request, stream and answer
/// types, so HTTP stays out of the domain.
pub trait VendorMcpPort: Send + Sync {
    /// What the adapter forwards unchanged: the method and headers.
    type Forwarded: Send + Sync;
    /// A body too large to keep.
    type Stream: Send;
    /// The vendor's answer, streamed back by the inbound adapter.
    type Answer: Send;

    /// Sends one attempt (1, or 2 for the replay after a refresh).
    fn send(
        &self,
        forwarded: &Self::Forwarded,
        url: &str,
        access_token: &str,
        body: ForwardBody<Self::Stream>,
        attempt: u8,
    ) -> impl Future<Output = Result<Self::Answer, VendorUnreachable>> + Send;

    /// The answer's HTTP status.
    fn status(answer: &Self::Answer) -> u16;
}
