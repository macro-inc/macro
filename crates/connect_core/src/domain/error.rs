//! The one error every Connect context returns.

/// What went wrong, in the terms the API answers with.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No such connection, customer, key or app: 404 `not_found`.
    #[error("connection not found")]
    NotFound,
    /// The user must connect again: 409 `needs_reauth`.
    #[error("connection needs reauthorization")]
    NeedsReauth,
    /// The customer key isn't one: 401.
    #[error("invalid customer key")]
    InvalidKey,
    /// Connect's database failed: 500.
    #[error("storage failed: {0}")]
    Storage(rootcause::Report),
    /// Sealing or opening a grant failed: 500.
    #[error("grant encryption failed")]
    Cipher,
    /// The request is wrong: 400 with this code.
    #[error("invalid request: {0}")]
    InvalidRequest(&'static str),
    /// The vendor's OAuth failed: 502 `oauth_failed`.
    #[error("OAuth operation failed")]
    OAuth,
    /// A connect session or OAuth state that doesn't exist or expired: 400.
    #[error("authorization state not found")]
    InvalidState,
    /// The request conflicts with what exists: 409 with this code.
    #[error("conflict: {0}")]
    Conflict(&'static str),
}

/// Mail that couldn't be delivered.
#[derive(Debug, thiserror::Error)]
#[error("delivery failed: {0}")]
pub struct MailError(pub String);
