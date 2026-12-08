//! The catalog's directory: the apps users browse, and the actions each
//! advertises before it is connected. [`connector`] serves the apps the
//! connector service serves and GitHub; [`native`] holds the metadata
//! shipped for them.

#[cfg(any(test, feature = "test-fakes"))]
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
#[cfg(any(test, feature = "test-fakes"))]
use connectors_core::models::ConnectorId;
#[cfg(any(test, feature = "test-fakes"))]
use macro_user_id::user_id::MacroUserIdStr;
#[cfg(any(test, feature = "test-fakes"))]
use rootcause::Report;

/// The connector's apps and GitHub.
pub(crate) mod connector;
/// The metadata shipped for the catalog's apps.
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
