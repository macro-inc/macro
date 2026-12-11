use crate::{SecretString, generated::types::ErrorResponse};

/// Stable safe failure categories; provider messages are never formatting fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A JWT/token is invalid or its policy denied the operation.
    Authentication,
    /// The namespace does not exist or cannot be selected.
    Namespace,
    /// The exact KV check-and-set version did not match.
    CasMismatch,
    /// The requested resource/version is missing.
    NotFound,
    /// A mount or auth method already exists at the path being enabled.
    PathInUse,
    /// The namespace being created is mid-creation or mid-deletion.
    NamespaceBusy,
    /// The server rejected a request for another reason.
    Rejected,
    /// Rate limit or server-side failure.
    Unavailable,
    /// Request timed out; a mutation may have been accepted.
    Timeout,
    /// Connection failed; acceptance is unknown.
    Transport,
    /// The response could not be decoded as the declared wire contract.
    InvalidResponse,
    /// A local endpoint, header or input is invalid.
    InvalidInput,
}

impl Cause {
    /// Stable snake_case name for span fields (`error.type`) and dashboards.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Authentication => "authentication",
            Self::Namespace => "namespace",
            Self::CasMismatch => "cas_mismatch",
            Self::NotFound => "not_found",
            Self::PathInUse => "path_in_use",
            Self::NamespaceBusy => "namespace_busy",
            Self::Rejected => "rejected",
            Self::Unavailable => "unavailable",
            Self::Timeout => "timeout",
            Self::Transport => "transport",
            Self::InvalidResponse => "invalid_response",
            Self::InvalidInput => "invalid_input",
        }
    }
}

/// Why OpenBao (or the transport to it) failed, from a fixed list of known
/// OpenBao error texts and transport failures. Safe to record: the provider's
/// own message never leaves `SecretString`, only which known shape it matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The server is sealed.
    Sealed,
    /// The node is a standby with no reachable active node.
    Standby,
    /// The token's policies do not allow the request.
    PermissionDenied,
    /// The login role does not exist on the mount.
    RoleNotFound,
    /// The login JWT failed validation (signature, claims, audience, expiry).
    JwtRejected,
    /// The token is missing, expired or revoked.
    InvalidToken,
    /// The namespace does not exist.
    NamespaceNotFound,
    /// A mount or auth method already uses the path.
    PathInUse,
    /// The namespace is mid-creation or mid-deletion.
    NamespaceBusy,
    /// The KV check-and-set version did not match.
    CasMismatch,
    /// No mount or handler serves the path.
    UnsupportedPath,
    /// A rate limit quota refused the request.
    RateLimited,
    /// OpenBao reported an internal error.
    InternalError,
    /// OpenBao answered with no error messages.
    NoMessage,
    /// OpenBao's messages matched none of the known shapes.
    Unrecognized,
    /// The connection could not be made (refused, DNS, TLS).
    Connect,
    /// The request or its response timed out.
    Timeout,
    /// The connection failed while sending or reading.
    Transport,
    /// The response did not decode as the declared wire contract.
    InvalidResponse,
    /// A local endpoint, header or input was invalid; nothing was sent.
    InvalidInput,
}

/// Known OpenBao error texts, matched case-insensitively, first match wins.
/// Order matters: specific shapes before the generic ones they contain.
const KNOWN_MESSAGES: &[(&str, Reason)] = &[
    ("is sealed", Reason::Sealed),
    ("node not active", Reason::Standby),
    ("standby", Reason::Standby),
    ("check-and-set parameter did not match", Reason::CasMismatch),
    ("being created or deleted", Reason::NamespaceBusy),
    ("already in use", Reason::PathInUse),
    ("namespace not found", Reason::NamespaceNotFound),
    ("could not be found", Reason::RoleNotFound),
    ("role not found", Reason::RoleNotFound),
    ("error validating token", Reason::JwtRejected),
    ("error validating claims", Reason::JwtRejected),
    ("failed to verify", Reason::JwtRejected),
    ("no known key", Reason::JwtRejected),
    ("invalid audience", Reason::JwtRejected),
    ("token is expired", Reason::JwtRejected),
    ("bound_subject", Reason::JwtRejected),
    ("does not match", Reason::JwtRejected),
    ("invalid token", Reason::InvalidToken),
    ("bad token", Reason::InvalidToken),
    ("missing client token", Reason::InvalidToken),
    ("permission denied", Reason::PermissionDenied),
    ("unsupported path", Reason::UnsupportedPath),
    ("no handler for route", Reason::UnsupportedPath),
    ("rate limit", Reason::RateLimited),
    ("internal error", Reason::InternalError),
];

impl Reason {
    /// Stable snake_case name for span fields (`openbao.reason`) and dashboards.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sealed => "sealed",
            Self::Standby => "standby",
            Self::PermissionDenied => "permission_denied",
            Self::RoleNotFound => "role_not_found",
            Self::JwtRejected => "jwt_rejected",
            Self::InvalidToken => "invalid_token",
            Self::NamespaceNotFound => "namespace_not_found",
            Self::PathInUse => "path_in_use",
            Self::NamespaceBusy => "namespace_busy",
            Self::CasMismatch => "cas_mismatch",
            Self::UnsupportedPath => "unsupported_path",
            Self::RateLimited => "rate_limited",
            Self::InternalError => "internal_error",
            Self::NoMessage => "no_message",
            Self::Unrecognized => "unrecognized",
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Transport => "transport",
            Self::InvalidResponse => "invalid_response",
            Self::InvalidInput => "invalid_input",
        }
    }

    /// The first known shape any of OpenBao's messages matches.
    pub(crate) fn classify(messages: &[SecretString]) -> Self {
        if messages.is_empty() {
            return Self::NoMessage;
        }
        let messages = messages
            .iter()
            .map(|message| message.expose().to_ascii_lowercase())
            .collect::<Vec<_>>();
        KNOWN_MESSAGES
            .iter()
            .find(|(text, _)| messages.iter().any(|message| message.contains(text)))
            .map_or(Self::Unrecognized, |(_, reason)| *reason)
    }

    fn local(cause: Cause) -> Self {
        match cause {
            Cause::Timeout => Self::Timeout,
            Cause::InvalidResponse => Self::InvalidResponse,
            Cause::InvalidInput => Self::InvalidInput,
            _ => Self::Transport,
        }
    }
}

/// Every `OpenBaoClient` call runs in a span named `openbao.<call>`.
const SPAN_PREFIX: &str = "openbao.";

/// The current span's name when it is an `OpenBaoClient` call span.
fn call_span() -> Option<&'static str> {
    tracing::Span::current()
        .metadata()
        .map(|metadata| metadata.name())
        .filter(|name| name.starts_with(SPAN_PREFIX))
}

/// A redacted provider failure, preserving its status and original error envelope.
///
/// Ordinary Debug, Display and source chains never reveal provider messages.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A server rejected the request; its original messages remain sensitive.
    #[error("OpenBao request failed ({cause:?}, status {status}, {})", reason.as_str())]
    Response {
        /// Fixed safe category for caller mapping.
        cause: Cause,
        /// HTTP response status.
        status: u16,
        /// Which known OpenBao error text the messages matched.
        reason: Reason,
        /// The `openbao.*` call span it failed in, such as `openbao.mounts`.
        operation: Option<&'static str>,
        /// Sensitive original error messages, redacted by ordinary formatting.
        messages: Vec<SecretString>,
    },
    /// The request could not be sent or its response could not be decoded.
    #[error("OpenBao client failed ({cause:?}, {})", reason.as_str())]
    Client {
        /// Fixed safe category; raw transport errors are never retained.
        cause: Cause,
        /// The transport failure's kind, such as a refused connection.
        reason: Reason,
        /// The `openbao.*` call span it failed in, if any.
        operation: Option<&'static str>,
    },
}

#[derive(Clone, Copy)]
pub(crate) enum Operation<'a> {
    Other,
    Login,
    Cas,
    Namespace,
    /// Enabling a mount or auth method.
    Enable,
    CreateNamespace,
    TotpCode(&'a str),
}

impl Error {
    pub(crate) fn local(cause: Cause) -> Self {
        Self::client(cause, Reason::local(cause))
    }

    fn client(cause: Cause, reason: Reason) -> Self {
        let error = Self::Client {
            cause,
            reason,
            operation: call_span(),
        };
        error.record();
        error
    }

    fn response(cause: Cause, status: u16, messages: Vec<SecretString>) -> Self {
        let error = Self::Response {
            cause,
            status,
            reason: Reason::classify(&messages),
            operation: call_span(),
            messages,
        };
        error.record();
        error
    }

    /// Stamp the failure on its `openbao.*` call span, so failed calls can be
    /// grouped by cause, status and reason in a trace search.
    fn record(&self) {
        if self.operation().is_none() {
            return;
        }
        let span = tracing::Span::current();
        span.record("error.type", self.cause().as_str());
        span.record("openbao.reason", self.reason().as_str());
        if let Some(status) = self.status() {
            span.record("http.response.status_code", i64::from(status));
        }
    }

    /// The `openbao.*` call that failed, when it ran inside its call span.
    pub fn operation(&self) -> Option<&'static str> {
        match self {
            Self::Response { operation, .. } | Self::Client { operation, .. } => *operation,
        }
    }

    /// Deliberate access to the original sensitive server messages.
    /// Never include these values in logs, tracing or public responses.
    pub fn provider_messages(&self) -> &[SecretString] {
        match self {
            Self::Response { messages, .. } => messages,
            Self::Client { .. } => &[],
        }
    }

    /// Safe category for policy-free caller mapping.
    pub fn cause(&self) -> Cause {
        match self {
            Self::Response { cause, .. } | Self::Client { cause, .. } => *cause,
        }
    }

    /// Which known OpenBao error text or transport failure this is.
    pub fn reason(&self) -> Reason {
        match self {
            Self::Response { reason, .. } | Self::Client { reason, .. } => *reason,
        }
    }

    /// HTTP status when retained by the generated response error.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Response { status, .. } => Some(*status),
            Self::Client { .. } => None,
        }
    }

    pub(crate) fn generated(
        error: progenitor_client::Error<ErrorResponse>,
        operation: Operation<'_>,
    ) -> Self {
        use progenitor_client::Error as WireError;
        match error {
            WireError::ErrorResponse(response) => {
                let status = response.status().as_u16();
                let messages = response.into_inner().errors;
                let missing_totp = if let Operation::TotpCode(name) = operation {
                    let expected = format!("unknown key: {name}");
                    status == 400 && messages.iter().any(|message| message.expose() == expected)
                } else {
                    false
                };
                // OpenBao's own race messages; the scoped provisioner re-reads
                // and verifies on both (`infra/openbao/openbao_provisioning.py`).
                let reports = |text: &str| {
                    status == 400
                        && messages
                            .iter()
                            .any(|message| message.expose().contains(text))
                };
                let cause = if matches!(operation, Operation::Enable) && reports("already in use") {
                    Cause::PathInUse
                } else if matches!(operation, Operation::CreateNamespace)
                    && reports("being created or deleted")
                {
                    Cause::NamespaceBusy
                } else if status == 400
                    && matches!(operation, Operation::Cas)
                    && messages.iter().any(|message| {
                        message.expose()
                            == "check-and-set parameter did not match the current version"
                    })
                {
                    Cause::CasMismatch
                } else if missing_totp {
                    Cause::NotFound
                } else if status == 404
                    && (matches!(operation, Operation::Namespace)
                        || messages
                            .iter()
                            .any(|message| message.expose() == "namespace not found"))
                {
                    Cause::Namespace
                } else if matches!(status, 401 | 403)
                    || (status == 400 && matches!(operation, Operation::Login))
                {
                    Cause::Authentication
                } else if status == 404 {
                    Cause::NotFound
                } else if status == 429 || status >= 500 {
                    Cause::Unavailable
                } else {
                    Cause::Rejected
                };
                Self::response(cause, status, messages)
            }
            WireError::CommunicationError(error) | WireError::ResponseBodyError(error) => {
                if error.is_timeout() {
                    Self::local(Cause::Timeout)
                } else if error.is_connect() {
                    Self::client(Cause::Transport, Reason::Connect)
                } else {
                    Self::local(Cause::Transport)
                }
            }
            WireError::InvalidRequest(_) => Self::local(Cause::InvalidInput),
            WireError::UnexpectedResponse(response) => {
                Self::response(Cause::Rejected, response.status().as_u16(), Vec::new())
            }
            // These errors can carry plaintext response bytes or request URLs.
            // Do not preserve them in std::error::Error::source or formatting.
            _ => Self::local(Cause::InvalidResponse),
        }
    }
}

#[cfg(test)]
mod test;
