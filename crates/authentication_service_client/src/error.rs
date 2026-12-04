#[derive(thiserror::Error, Debug, serde::Serialize)]
#[serde(tag = "type")]
pub enum AuthServiceClientError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("not found")]
    NotFound,
    #[error("internal server error: {details}")]
    InternalServerError { details: String },
    #[error("unable to build request: {details}")]
    RequestBuildError { details: String },
    #[error("{}", .0.message)]
    Generic(GenericErrorResponse),
}

#[derive(serde::Serialize, Debug)]
pub struct GenericErrorResponse {
    pub message: String,
}

impl From<anyhow::Error> for GenericErrorResponse {
    fn from(err: anyhow::Error) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

impl From<anyhow::Error> for AuthServiceClientError {
    fn from(err: anyhow::Error) -> Self {
        AuthServiceClientError::Generic(GenericErrorResponse::from(err))
    }
}

/// Why a send failed, as fixed words: reqwest's own `Display` stops at
/// "error sending request" and leaves out why (refused, reset, timed out),
/// which is the part anyone debugging needs. The causes' own text is left
/// out: it can quote what the peer sent (a TLS certificate's names, an HTTP/2
/// GOAWAY's debug data). The URL is left out: it can name the user.
pub(crate) fn send_failure(error: reqwest::Error) -> AuthServiceClientError {
    AuthServiceClientError::RequestBuildError {
        details: why_not_sent(&error.without_url()),
    }
}

fn why_not_sent(error: &reqwest::Error) -> String {
    let stage = if error.is_timeout() {
        "timed out"
    } else if error.is_connect() {
        "could not connect"
    } else {
        "failed"
    };
    let io = std::iter::successors(std::error::Error::source(error), |cause| cause.source())
        .find_map(|cause| cause.downcast_ref::<std::io::Error>());
    match io {
        Some(io) => format!("{error}: {stage}: {}", io.kind()),
        None => format!("{error}: {stage}"),
    }
}

#[cfg(test)]
mod test;
