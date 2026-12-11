//! Catalog tables for tests and fakes, built row by row (feature
//! `test-fakes`): `CatalogFixture::default().serving(..).deprecating(..)`.

use super::{
    CatalogInvalid, CatalogTable, Icon, IntegrationApp, IntegrationRow, ServingStatus, SourceAppId,
    SourceState,
};
use crate::models::ConnectorId;
use crate::source::SourceId;

/// A vendor-style icon for `name` in tests: `https://icons.example.com/<name>.png`.
pub fn icon(name: &str) -> Icon {
    Icon::parse(&format!("https://icons.example.com/{name}.png"))
        .unwrap_or_else(|_| panic!("{name} makes an icon URL"))
}

/// A catalog being built for a test.
#[derive(Clone, Debug, Default)]
pub struct CatalogFixture {
    sources: Vec<SourceState>,
    rows: Vec<IntegrationRow>,
    apps: Vec<IntegrationApp>,
}

impl CatalogFixture {
    /// With `source` in `status`, saying `copy` to users.
    #[must_use]
    pub fn source(mut self, source: SourceId, status: ServingStatus, copy: Option<&str>) -> Self {
        let mut state = SourceState::healthy(source).with_status(status);
        state.user_copy = copy.map(str::to_owned);
        self.sources.push(state);
        self
    }

    /// With a row of `integration` on `source` as `source_app`, in `status`.
    #[must_use]
    pub fn row(
        mut self,
        integration: &str,
        source: SourceId,
        source_app: &str,
        status: ServingStatus,
    ) -> Self {
        self.rows.push(
            IntegrationRow::healthy(id(integration), source, app(source_app)).with_status(status),
        );
        self
    }

    /// With a healthy (serving) row.
    #[must_use]
    pub fn serving(self, integration: &str, source: SourceId, source_app: &str) -> Self {
        self.row(integration, source, source_app, ServingStatus::Healthy)
    }

    /// With a deprecating row.
    #[must_use]
    pub fn deprecating(self, integration: &str, source: SourceId, source_app: &str) -> Self {
        self.row(integration, source, source_app, ServingStatus::Deprecating)
    }

    /// With a deprecated row.
    #[must_use]
    pub fn deprecated(self, integration: &str, source: SourceId, source_app: &str) -> Self {
        self.row(integration, source, source_app, ServingStatus::Deprecated)
    }

    /// With the last row added made an endpoint of `parent`.
    #[must_use]
    pub fn part_of(mut self, parent: &str) -> Self {
        if let Some(row) = self.rows.pop() {
            self.rows.push(row.part_of(id(parent)));
        }
        self
    }

    /// With the last row added saying `copy` to users.
    #[must_use]
    pub fn copy(mut self, copy: &str) -> Self {
        if let Some(row) = self.rows.pop() {
            self.rows.push(row.with_copy(copy));
        }
        self
    }

    /// With `integration` named `name`, described by `description`.
    #[must_use]
    pub fn named(mut self, integration: &str, name: &str, description: Option<&str>) -> Self {
        let mut named = IntegrationApp::named(id(integration), name);
        named.description = description.map(str::to_owned);
        self.apps.push(named);
        self
    }

    /// The table, checked.
    pub fn try_build(self) -> Result<CatalogTable, CatalogInvalid> {
        CatalogTable::new(self.sources, self.rows).map(|table| table.with_apps(self.apps))
    }

    /// The table; panics on a table that breaks the catalog's rules (a
    /// test's mistake).
    pub fn build(self) -> CatalogTable {
        self.try_build().expect("a valid test catalog")
    }
}

fn id(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).expect("a valid integration id")
}

fn app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).expect("a valid source app id")
}
