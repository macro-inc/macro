//! [`VendorFailure`] for reqwest's answers: every outbound vendor client
//! classifies its failures here, never by its own reading of a status.

pub use crate::domain::vendor::{VendorFailure, retry_transient};

/// A request that got no answer. Only a request reqwest couldn't build
/// (a bad URL, a bad header) is final; anything on the wire (no connection,
/// a timeout, a dropped body) is the vendor or the network failing.
pub fn of_transport(error: &reqwest::Error) -> VendorFailure {
    if error.is_builder() {
        VendorFailure::Final
    } else {
        VendorFailure::Transient
    }
}

/// A vendor's answer: `None` when it succeeded.
pub fn of_response(response: &reqwest::Response) -> Option<VendorFailure> {
    VendorFailure::of_status(response.status().as_u16())
}

/// How long a vendor's Retry-After asks to wait, when it gives seconds (as
/// Exa does). A date, or anything unreadable, is `None`: the backoff alone.
pub fn retry_after(response: &reqwest::Response) -> Option<std::time::Duration> {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(std::time::Duration::from_secs)
}

/// A sent request's outcome: `None` when the vendor answered with success.
pub fn of_result(result: &Result<reqwest::Response, reqwest::Error>) -> Option<VendorFailure> {
    match result {
        Ok(response) => of_response(response),
        Err(error) => Some(of_transport(error)),
    }
}

#[cfg(test)]
mod test;
