//! What the gateway's policy reads and answers with.

use bytes::Bytes;

/// The largest request body the gateway keeps to send again after a refresh.
pub const RETRY_BODY_LIMIT: usize = 1024 * 1024;

/// Who answers an app's MCP: Connect's own API connector, or the vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Route {
    /// A live app whose connector is an API: Connect serves its MCP.
    ApiConnector,
    /// Every other app: the vendor's own MCP server.
    Vendor,
}

/// The HTTP methods the gateway's route takes, as the policy reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpMethod {
    /// A JSON-RPC message.
    Post,
    /// The server's event stream.
    Get,
    /// Ends a session.
    Delete,
}

/// A request body: whole, and so sent again after a refresh, up to
/// [`RETRY_BODY_LIMIT`]; past it, the adapter's stream, sent once.
pub enum ForwardBody<S> {
    /// The whole body.
    Replayable(Bytes),
    /// A body too large to keep, streamed through.
    Streaming(S),
}

/// One client request for a vendor: its method, what the adapter forwards
/// as it is (headers), and its body.
pub struct McpRequest<R, S> {
    /// The HTTP method.
    pub method: McpMethod,
    /// What the adapter sends unchanged.
    pub forwarded: R,
    /// The body.
    pub body: ForwardBody<S>,
}

/// What a request body says: its JSON-RPC method and, for `tools/call`, the
/// tool it names.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct McpCall {
    /// The JSON-RPC method, when the body is JSON with one.
    pub method: Option<String>,
    /// The tool a `tools/call` names (empty when it names none).
    pub tool: Option<String>,
}

/// How a request went with the vendor's 401s: the proxy span's
/// `refresh_retry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RefreshRetry {
    /// No refresh: the vendor took the token, or the request ended a session.
    None,
    /// Refreshed after a 401, and the replay went through.
    Success,
    /// The replay got a 401 too.
    #[strum(serialize = "second_401")]
    SecondUnauthorized,
    /// The refresh itself failed.
    RefreshFailed,
    /// A 401 on a body too large to send again: the 401 goes back.
    BodyTooLarge,
    /// The vendor never answered.
    VendorError,
}

/// Why the gateway answers with its own error instead of the vendor's.
#[derive(Debug)]
pub enum ProxyError {
    /// The connection or its grant, as connections answer.
    Domain(connect_core::domain::Error),
    /// The vendor never answered.
    VendorUnreachable,
    /// A refresh gave a new token for a body that was already sent.
    NothingToReplay,
}

/// The vendor's MCP server didn't answer: no connection, a timeout, a
/// broken request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorUnreachable;
