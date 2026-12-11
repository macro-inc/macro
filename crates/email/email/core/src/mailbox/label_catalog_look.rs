//! Reading Gmail's label list again when someone looks at labels.
//!
//! Gmail pushes for a label created, renamed or deleted, and while
//! `enable-gmail-label-change-reads` is on that push reads the list at once.
//! A push can still be lost, or land with mail in one
//! history read, and then a mailbox that gets no more mail never shows the
//! change. A look asks inbox sync to read the list of each Gmail inbox the
//! person can see whose refresh window has passed. Inbox sync claims that same
//! window, so pushes of mail and looks share one read per mailbox per window.

mod ports;

#[cfg(test)]
mod test;

pub use ports::*;

use super::inbox_sync::CATALOG_REFRESH_EVERY;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::field;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum LabelCatalogLookError {
    #[error("unable to list the inboxes whose labels were looked at")]
    InboxesUnavailable,
}

pub struct LabelCatalogLookService<I, W, Q> {
    pub inboxes: I,
    pub window: W,
    pub requests: Q,
}

impl<I: LookedAtInboxes, W: LabelCatalogWindow, Q: LabelCatalogRequests>
    LabelCatalogLookService<I, W, Q>
{
    /// Asks for a fresh read of each Gmail inbox `viewer` owns or is a
    /// delegate of, at most once per mailbox per refresh window. A read that
    /// can't be asked for waits for the next push or the next window; only an
    /// unreadable inbox list fails.
    #[tracing::instrument(
        name = "email.label_catalog.look",
        skip_all,
        fields(inboxes = field::Empty, requested = field::Empty)
    )]
    pub async fn look(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> Result<(), LabelCatalogLookError> {
        let inboxes = self.inboxes.gmail_inboxes(viewer).await.map_err(|error| {
            tracing::error!(error = ?error, "unable to list the inboxes whose labels were looked at");
            LabelCatalogLookError::InboxesUnavailable
        })?;
        let span = tracing::Span::current();
        span.record("inboxes", inboxes.len());

        let mut requested = 0usize;
        for link_id in inboxes {
            match self.window.reserve(link_id, CATALOG_REFRESH_EVERY).await {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::warn!(%link_id, error = ?error, "could not read the label catalog window; the next push reads it");
                    continue;
                }
            }
            if let Err(error) = self.requests.request(link_id).await {
                tracing::warn!(%link_id, error = ?error, "could not ask for a label catalog read; the next look or push reads it");
                if let Err(error) = self.window.release(link_id).await {
                    tracing::warn!(%link_id, error = ?error, "could not give back the label catalog look");
                }
                continue;
            }
            requested += 1;
        }
        span.record("requested", requested);
        Ok(())
    }
}
