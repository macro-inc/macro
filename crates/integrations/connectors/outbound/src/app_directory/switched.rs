//! The catalog's top directory: the live one (the hosted directory merged
//! with the native catalog) or the offline one (the native catalog and the
//! hosted directory's snapshot, greyed out), chosen per user by the
//! Pipedream outage switch. Without the hosted directory configured it is
//! always the offline one.

use crate::pipedream_outage_flag::PipedreamOutage;
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Marks the cursors of the offline directory's pages, so a page keeps its
/// directory even if the switch flips while a user scrolls.
const OFFLINE: &str = "offline:";

/// [`AppDirectory`] that is the live or the offline directory per user.
pub(crate) struct SwitchedAppDirectory<P> {
    live: Option<Arc<dyn AppDirectory>>,
    offline: Arc<dyn AppDirectory>,
    outage: P,
}

impl<P: PipedreamOutage> SwitchedAppDirectory<P> {
    /// `live` (when the hosted directory is configured) unless `outage` is
    /// on for the user, else `offline`.
    pub(crate) fn new(
        live: Option<Arc<dyn AppDirectory>>,
        offline: Arc<dyn AppDirectory>,
        outage: P,
    ) -> Self {
        Self {
            live,
            offline,
            outage,
        }
    }

    /// The live directory, unless the user is to see the offline one.
    async fn live(&self, user: &MacroUserIdStr<'static>) -> Option<&Arc<dyn AppDirectory>> {
        let live = self.live.as_ref()?;
        let in_outage = self.outage.in_outage(user).await;
        tracing::Span::current().record("pipedream_outage", in_outage);
        (!in_outage).then_some(live)
    }
}

#[async_trait::async_trait]
impl<P: PipedreamOutage> AppDirectory for SwitchedAppDirectory<P> {
    #[tracing::instrument(name = "connectors.catalog_directory", skip_all, err, fields(pipedream_outage = tracing::field::Empty))]
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        if let Some(offset) = cursor.and_then(|cursor| cursor.strip_prefix(OFFLINE)) {
            let page = self
                .offline
                .search(user, search, Some(offset), limit)
                .await?;
            return Ok(offline_page(page));
        }
        match self.live(user).await {
            Some(live) => live.search(user, search, cursor, limit).await,
            None => {
                let page = self.offline.search(user, search, cursor, limit).await?;
                Ok(offline_page(page))
            }
        }
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        match self.live(user).await {
            Some(live) => live.retrieve(user, app).await,
            None => self.offline.retrieve(user, app).await,
        }
    }

    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        match self.live(user).await {
            Some(live) => live.tools(user, app).await,
            None => self.offline.tools(user, app).await,
        }
    }

    async fn unavailable(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<BTreeSet<ConnectorId>, Report> {
        match self.live(user).await {
            Some(live) => live.unavailable(user).await,
            None => self.offline.unavailable(user).await,
        }
    }
}

/// `page` with its cursor marked as the offline directory's.
fn offline_page(mut page: CatalogPage) -> CatalogPage {
    page.next_cursor = page.next_cursor.map(|cursor| format!("{OFFLINE}{cursor}"));
    page
}
