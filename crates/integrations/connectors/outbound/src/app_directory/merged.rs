//! The catalog of a process with the hosted directory: its apps, with the
//! native catalog's entry for every app a native source serves.
//!
//! - Browsing goes in the hosted directory's order (most popular first).
//!   Where a native source serves an app, the native entry replaces the
//!   hosted one: its name, icon and description, and no advertised actions,
//!   since the hosted directory's actions are not what the native server
//!   offers. After the hosted directory's last page come the native apps it
//!   does not list (apps only Macro Connect serves).
//! - When the hosted directory fails on a first page, the native catalog
//!   answers alone, so users can still browse and connect every app a
//!   native source serves. A failure further into its pages is an error: the
//!   pages already shown were its order.
//! - Looking up one app asks the native catalog first.

use crate::app_directory::native::{NativeApp, NativeAppDirectory, page};
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{MacroConnectEnabledFlagReader, OverlayCatalog};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;

#[cfg(test)]
mod test;

/// Where a page continues.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cursor<'a> {
    /// The hosted directory's next page, by its own cursor.
    Hosted(&'a str),
    /// The native catalog alone, from an offset: the hosted directory was
    /// down on the first page.
    Native(&'a str),
    /// The native apps the hosted directory does not list, from an offset,
    /// after its last page.
    Beyond(&'a str),
}

const HOSTED: &str = "hosted:";
const NATIVE: &str = "native:";
const BEYOND: &str = "beyond:";

impl<'a> Cursor<'a> {
    fn parse(cursor: &'a str) -> Result<Self, Report> {
        if let Some(rest) = cursor.strip_prefix(HOSTED) {
            Ok(Self::Hosted(rest))
        } else if let Some(rest) = cursor.strip_prefix(NATIVE) {
            Ok(Self::Native(rest))
        } else if let Some(rest) = cursor.strip_prefix(BEYOND) {
            Ok(Self::Beyond(rest))
        } else {
            Err(rootcause::report!("not a catalog cursor"))
        }
    }
}

/// Prefix each of `page`'s cursors with `tag`.
fn tagged(mut page: CatalogPage, tag: &str) -> CatalogPage {
    page.next_cursor = page.next_cursor.map(|cursor| format!("{tag}{cursor}"));
    page
}

/// [`AppDirectory`] over the hosted directory and the native catalog.
pub(crate) struct MergedAppDirectory<O, F, H> {
    native: NativeAppDirectory<O, F>,
    hosted: H,
}

impl<O, F, H> MergedAppDirectory<O, F, H> {
    /// The hosted directory, with the native catalog's entries winning.
    pub(crate) fn new(native: NativeAppDirectory<O, F>, hosted: H) -> Self {
        Self { native, hosted }
    }
}

impl<O, F, H> MergedAppDirectory<O, F, H>
where
    O: OverlayCatalog,
    F: MacroConnectEnabledFlagReader,
    H: AppDirectory,
{
    /// A page of the hosted directory, with native entries in place of the
    /// apps a native source serves, continuing past its end into the native
    /// apps it does not list.
    async fn hosted_page(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        let (hosted, native) = futures::join!(
            self.hosted.search(user, search, cursor, limit),
            self.native.apps(user),
        );
        let (hosted, native) = (hosted?, native?);
        let served: HashMap<ConnectorId, CatalogApp> = native
            .iter()
            .map(|native| (native.app.id.clone(), native.app.clone()))
            .collect();

        let apps = hosted
            .apps
            .into_iter()
            .map(|app| served.get(&app.id).cloned().unwrap_or(app))
            .collect();
        let next_cursor = match hosted.next_cursor {
            Some(next) => Some(format!("{HOSTED}{next}")),
            None => {
                let beyond = Self::beyond(native);
                let any = page(beyond, search, None, 1)?;
                (!any.apps.is_empty()).then(|| format!("{BEYOND}0"))
            }
        };

        Ok(CatalogPage { apps, next_cursor })
    }

    /// The native apps the hosted directory does not list.
    fn beyond(native: Vec<NativeApp>) -> Vec<NativeApp> {
        native
            .into_iter()
            .filter(|native| !native.hosted_lists_it)
            .collect()
    }

    /// Whether a native source serves `app` for `user`.
    async fn native_app(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        self.native.retrieve(user, app).await
    }
}

#[async_trait::async_trait]
impl<O, F, H> AppDirectory for MergedAppDirectory<O, F, H>
where
    O: OverlayCatalog,
    F: MacroConnectEnabledFlagReader,
    H: AppDirectory,
{
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        match cursor.map(Cursor::parse).transpose()? {
            None => match self.hosted_page(user, search, None, limit).await {
                Ok(page) => Ok(page),
                Err(error) => {
                    tracing::warn!(error = ?error, "the hosted app directory failed; answering from the native catalog");
                    let page = self.native.search(user, search, None, limit).await?;
                    Ok(tagged(page, NATIVE))
                }
            },
            Some(Cursor::Hosted(next)) => self.hosted_page(user, search, Some(next), limit).await,
            Some(Cursor::Native(offset)) => {
                let page = self
                    .native
                    .search(user, search, Some(offset), limit)
                    .await?;
                Ok(tagged(page, NATIVE))
            }
            Some(Cursor::Beyond(offset)) => {
                let beyond = Self::beyond(self.native.apps(user).await?);
                let page = page(beyond, search, Some(offset), limit)?;
                Ok(tagged(page, BEYOND))
            }
        }
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        if let Some(native) = self.native_app(user, app).await? {
            return Ok(Some(native));
        }
        self.hosted.retrieve(user, app).await
    }

    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        if self.native_app(user, app).await?.is_some() {
            return self.native.tools(user, app).await;
        }
        self.hosted.tools(user, app).await
    }
}
