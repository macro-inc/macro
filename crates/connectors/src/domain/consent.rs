//! Macro Connect consents in flight.
//!
//! Connect's consent page ends by sending the browser to Macro's
//! unauthenticated consent callback. Starting a connect mints a one-time id,
//! remembers whose connect it is and for which app under it, and puts it on
//! that redirect; the callback takes it back to learn which connect to check.
//! The id only selects a connect: Connect's own API stays the proof that it
//! finished.

use crate::domain::models::ConnectorId;
use crate::domain::ports::PendingConsentStore;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Random bytes in a consent id: 256 bits, so it cannot be guessed.
const CONSENT_ID_BYTES: u32 = 32;

/// A connect a user started and has not come back from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingConsent {
    /// Whose connect it is.
    pub(crate) user: MacroUserIdStr<'static>,
    /// The app they are connecting.
    pub(crate) app: ConnectorId,
}

/// The one-time id a pending consent is kept under: URL-safe, unguessable,
/// and never logged.
pub(crate) struct ConsentId(String);

impl ConsentId {
    /// A fresh random id.
    fn mint() -> Self {
        Self(oauth2::CsrfToken::new_random_len(CONSENT_ID_BYTES).into_secret())
    }

    /// The id as it goes on the callback URL.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ConsentId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConsentId([REDACTED])")
    }
}

/// The Connect consents in flight, shared by the Connect source, which
/// starts them, and the consent callback, which takes them back.
#[derive(Clone)]
pub struct PendingConsents {
    store: Arc<dyn PendingConsentStore>,
}

impl PendingConsents {
    /// Consents kept in `store`.
    pub(crate) fn new(store: Arc<dyn PendingConsentStore>) -> Self {
        Self { store }
    }

    /// Remember that `user` is consenting to `app`, under a fresh id for the
    /// callback URL.
    pub(crate) async fn begin(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<ConsentId, rootcause::Report> {
        let id = ConsentId::mint();
        let consent = PendingConsent {
            user: user.clone(),
            app: app.clone(),
        };
        self.store.save(id.as_str(), &consent).await?;
        Ok(id)
    }

    /// The consent kept under `id`, at most once: `None` for an id never
    /// minted, already taken or expired.
    pub(crate) async fn take(&self, id: &str) -> Result<Option<PendingConsent>, rootcause::Report> {
        self.store.take(id).await
    }
}
