//! The native and connector catalog, gated by the rollout flag.

#[cfg(any(test, feature = "test-fakes"))]
use {
    connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage},
    connectors_core::models::ConnectorId,
    macro_user_id::user_id::MacroUserIdStr,
    rootcause::Report,
};

pub(crate) mod native;

/// A directory with no apps, for tests of routes that need none.
#[cfg(any(test, feature = "test-fakes"))]
pub(crate) struct NoAppDirectory;

#[cfg(any(test, feature = "test-fakes"))]
#[async_trait::async_trait]
impl AppDirectory for NoAppDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, Report> {
        Ok(CatalogPage::default())
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(None)
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}
