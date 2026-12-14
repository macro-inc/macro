//! Why an email links read or write failed.

use macro_user_id::error::ParseErr;
use uuid::Uuid;

/// Why an email links read or write failed.
#[derive(Debug, thiserror::Error)]
pub enum EmailLinksError {
    /// A required argument was empty, named as the caller knows it.
    #[error("{0} cannot be empty")]
    Empty(&'static str),
    /// Connecting refused a link that is still being deleted: reviving it
    /// would resume sync on a link whose data is mid-purge.
    #[error("email link for {fusionauth_user_id} is being deleted; retry once it is gone")]
    BeingDeleted {
        /// The FusionAuth user whose link it is.
        fusionauth_user_id: String,
    },
    /// No link has this id.
    #[error("no email_links row found for link_id {0}")]
    NotFound(Uuid),
    /// The database refused or could not run a statement. The `sqlx::Error`
    /// stays in the source chain, where callers look for a SQLSTATE.
    #[error("email links database query failed: {0}")]
    Database(#[from] sqlx::Error),
    /// A stored value does not decode (a link's macro_id or address that does
    /// not parse, a count that does not fit its type).
    #[error("email links could not decode a stored value: {0}")]
    Internal(rootcause::Report),
}

impl From<ParseErr> for EmailLinksError {
    fn from(error: ParseErr) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

impl From<std::num::TryFromIntError> for EmailLinksError {
    fn from(error: std::num::TryFromIntError) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}
