//! The claim: the enrollment's one-time secret for this computer's guest
//! credential, at `POST {agent_harness_url}/computers/{id}/guest/claim`.

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use super::enrollment::GuestEnrollment;
use super::state::Credential;

/// Why a claim gave no credential. Never carries the secret.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ClaimError {
    /// 401: the harness doesn't know the secret.
    #[error("the harness refused the enrollment's secret")]
    Refused,
    /// 409: this generation's credential was claimed already.
    #[error("this generation's credential was claimed already")]
    AlreadyClaimed,
    /// 410: the computer has a newer enrollment than this one.
    #[error("the enrollment is older than the computer's")]
    Stale,
    /// Any other answer.
    #[error("the harness answered the claim with {0}")]
    Unexpected(StatusCode),
    /// The request or its answer failed.
    #[error("the claim failed: {0}")]
    Internal(rootcause::Report),
}

impl ClaimError {
    fn kind(&self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::AlreadyClaimed => "already_claimed",
            Self::Stale => "stale",
            Self::Unexpected(_) => "unexpected",
            Self::Internal(_) => "failed",
        }
    }
}

#[derive(Serialize)]
struct ClaimRequest<'a> {
    generation: u64,
    secret: &'a str,
}

#[derive(Deserialize)]
struct ClaimAnswer {
    credential: String,
}

/// Claim a credential for `enrollment`.
pub(crate) async fn claim(
    http: &reqwest::Client,
    enrollment: &GuestEnrollment,
) -> Result<Credential, ClaimError> {
    let span = tracing::info_span!(
        "teammates.guest.claim",
        computer_id = %enrollment.computer_id,
        generation = %enrollment.generation,
        outcome = tracing::field::Empty,
    );
    let claimed = tracing::Instrument::instrument(send(http, enrollment), span.clone()).await;
    let outcome = match &claimed {
        Ok(_) => "claimed",
        Err(error) => {
            tracing::warn!(parent: &span, error = %error, "teammate guest claim failed");
            error.kind()
        }
    };
    span.record("outcome", outcome);
    claimed
}

async fn send(
    http: &reqwest::Client,
    enrollment: &GuestEnrollment,
) -> Result<Credential, ClaimError> {
    let url = format!(
        "{}/computers/{}/guest/claim",
        enrollment
            .deployment
            .agent_harness_url
            .as_str()
            .trim_end_matches('/'),
        enrollment.computer_id
    );
    let mut headers = reqwest::header::HeaderMap::new();
    macro_tower_layers::inject_trace_headers(&mut headers);
    let response = http
        .post(url)
        .headers(headers)
        .json(&ClaimRequest {
            generation: u64::from(enrollment.generation.get()),
            secret: enrollment.secret.expose(),
        })
        .send()
        .await
        .map_err(|error| ClaimError::Internal(error.into()))?;
    match response.status() {
        StatusCode::OK => {}
        StatusCode::UNAUTHORIZED => return Err(ClaimError::Refused),
        StatusCode::CONFLICT => return Err(ClaimError::AlreadyClaimed),
        StatusCode::GONE => return Err(ClaimError::Stale),
        status => return Err(ClaimError::Unexpected(status)),
    }
    let answer: ClaimAnswer = response
        .json()
        .await
        .map_err(|_| ClaimError::Internal(rootcause::report!("the claim's answer is not JSON")))?;
    let credential = zeroize::Zeroizing::new(answer.credential);
    Credential::parse(&credential).map_err(|error| ClaimError::Internal(error.into()))
}
