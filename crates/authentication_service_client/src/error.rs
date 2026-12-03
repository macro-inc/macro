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

/// A failed send, with every cause under it. reqwest's own `Display` stops at
/// "error sending request" and leaves out why (refused, reset, TLS, DNS),
/// which is the part anyone debugging needs. The URL is left out: it can name
/// the user. An I/O cause is named by its kind alone.
pub(crate) fn send_failure(error: reqwest::Error) -> AuthServiceClientError {
    let error = error.without_url();
    let mut details = error.to_string();
    let mut cause = std::error::Error::source(&error);
    while let Some(next) = cause {
        details.push_str(": ");
        // An I/O error's text can quote what the upstream presented (a TLS
        // certificate's names and addresses): name only its kind.
        if let Some(io) = next.downcast_ref::<std::io::Error>() {
            details.push_str(&io.kind().to_string());
            break;
        }
        details.push_str(&next.to_string());
        cause = next.source();
    }
    AuthServiceClientError::RequestBuildError { details }
}

#[cfg(test)]
mod test;
