//! What the authentication service's link callback leaves for a finished
//! sign-in, for scenarios that record one in its stead.

use base64::Engine;
use email_core::inbox_link_completion::LinkCompletionToken;
use rootcause::prelude::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The token the callback hands the browser that consented to `attempt`.
/// Derived from the attempt, so a recorded sign-in and its `POST
/// /email/init` agree without carrying it.
fn completion(attempt: Uuid) -> Result<LinkCompletionToken, Report> {
    let seed = Sha256::digest(attempt.as_bytes());
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(seed)
        .parse::<LinkCompletionToken>()
        .context("a SHA-256 digest is a completion token's length")?)
}

/// The digest the callback stores on `attempt` (`completion_digest`).
pub fn sign_in_completion_digest(attempt: Uuid) -> Result<Vec<u8>, Report> {
    Ok(completion(attempt)?.digest().as_bytes().to_vec())
}

/// The `POST /email/init` path that finishes `attempt` from the browser
/// that consented to it.
pub fn finish_sign_in_path(attempt: Uuid) -> Result<String, Report> {
    let token = completion(attempt)?.encode();
    Ok(format!(
        "/email/init?link_id={attempt}&completion_token={token}"
    ))
}
