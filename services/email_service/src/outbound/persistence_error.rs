//! Preserves legacy operation errors across the email domain boundary.

#[cfg(test)]
mod test;

/// Keep the original error's formatting both for moved logs and inbound response mapping.
#[derive(thiserror::Error)]
#[error(transparent)]
pub struct InboxPersistenceError(#[from] anyhow::Error);

impl std::fmt::Debug for InboxPersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

/// Keeps the link error's source chain, so a lock timeout or SQLSTATE in it stays visible.
impl From<email_links_outbound::EmailLinksError> for InboxPersistenceError {
    fn from(error: email_links_outbound::EmailLinksError) -> Self {
        Self(error.into())
    }
}

/// A statement error from a store that returns `sqlx` errors, wrapped as the
/// legacy stores wrap theirs so its cause chain still holds the `sqlx::Error`.
impl From<sqlx::Error> for InboxPersistenceError {
    fn from(error: sqlx::Error) -> Self {
        Self(anyhow::Error::from(error))
    }
}

impl InboxPersistenceError {
    pub fn into_inner(self) -> anyhow::Error {
        self.0
    }
}
