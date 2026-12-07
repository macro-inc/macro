//! The `mail` area over email_service's `POST /internal/admin/mail`, which
//! holds the mail provider key and `agent_mailbox`: the harness forwards the
//! command as is, with the internal key and the trace context.

use std::time::Duration;

use macro_auth::constant::INTERNAL_API_KEY_HEADER;
use reqwest::header::{HeaderMap, HeaderValue};

use teammates_control_core::areas::mail::{
    MAIL_ADMIN_PATH, MailAdminRefusal, MailCommand, MailOutcome,
};
use teammates_control_core::{AdminError, MailArea};

/// How long email_service has to answer: a listing reads every mailbox's
/// newest message.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// email_service's `mail` area.
pub struct EmailServiceMail {
    client: reqwest::Client,
    url: String,
    key: HeaderValue,
}

/// Why [`EmailServiceMail`] could not be built.
#[derive(Debug, thiserror::Error)]
pub enum EmailServiceMailError {
    /// The internal key is not a header value.
    #[error("the internal API key is not a header value")]
    Key,
    /// The HTTP client could not be built.
    #[error("the HTTP client could not be built")]
    Client(#[source] reqwest::Error),
}

impl EmailServiceMail {
    /// A client of email_service at `base` (its `EmailServiceUrl`), as the
    /// internal caller holding `internal_api_key`.
    pub fn new(base: &str, internal_api_key: &str) -> Result<Self, EmailServiceMailError> {
        let mut key =
            HeaderValue::from_str(internal_api_key).map_err(|_| EmailServiceMailError::Key)?;
        key.set_sensitive(true);
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(EmailServiceMailError::Client)?,
            url: format!("{}{MAIL_ADMIN_PATH}", base.trim_end_matches('/')),
            key,
        })
    }
}

impl MailArea for EmailServiceMail {
    #[tracing::instrument(
        name = "teammates.admin.mail.forward",
        skip_all,
        fields(http.response.status_code = tracing::field::Empty),
        err
    )]
    async fn run(&self, command: MailCommand) -> Result<MailOutcome, AdminError> {
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        headers.insert(INTERNAL_API_KEY_HEADER, self.key.clone());
        let response = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(&command)
            .send()
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "email_service could not be reached");
                AdminError::Upstream {
                    message: "email_service could not be reached".to_owned(),
                }
            })?;
        let status = response.status();
        tracing::Span::current().record("http.response.status_code", status.as_u16());
        let body = response.bytes().await.map_err(|error| {
            tracing::error!(error = ?error, "email_service's answer could not be read");
            AdminError::Upstream {
                message: "email_service's answer could not be read".to_owned(),
            }
        })?;
        if status.is_success() {
            return serde_json::from_slice(&body).map_err(|error| {
                tracing::error!(error = ?error, "email_service answered no mail outcome");
                AdminError::Upstream {
                    message: "email_service answered no mail outcome".to_owned(),
                }
            });
        }
        Err(
            serde_json::from_slice::<MailAdminRefusal>(&body).map_or_else(
                |_| AdminError::Upstream {
                    message: format!("email_service answered {status}"),
                },
                admin_error,
            ),
        )
    }
}

/// The control plane's error for email_service's refusal: the same kind and
/// message, as the same JSON.
fn admin_error(refusal: MailAdminRefusal) -> AdminError {
    match refusal {
        MailAdminRefusal::Invalid { message } => AdminError::Invalid { message },
        MailAdminRefusal::NotFound { message } => AdminError::NotFound { message },
        MailAdminRefusal::Refused { message } => AdminError::Refused { message },
        MailAdminRefusal::Upstream { message } => AdminError::Upstream { message },
        MailAdminRefusal::Internal => AdminError::Internal,
    }
}

#[cfg(test)]
mod test;
