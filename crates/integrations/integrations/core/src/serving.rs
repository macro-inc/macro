//! Macro's catalog of who serves what: the `sources`, `integration_sources`
//! and `integration_apps` tables, as the domain reads them.
//!
//! An integration is Macro's own app identity ([`ConnectorId`]), named and
//! described once ([`IntegrationApp`]). A source is a provider that runs
//! sign-in, holds the vendor's token and proxies calls ([`SourceId`]). One
//! row per integration × source that can serve it ([`IntegrationRow`]); each
//! row and each source has a [`ServingStatus`]. The tables are the same for
//! every user.
//!
//! - **Resolve** (an existing connection): a connection held at a source
//!   resolves through that source's row for its source app, whatever the
//!   row's status. The catalog never moves a connection.
//! - **Place** (a new connection): it goes to the integration's one serving
//!   row (healthy or degraded, on a source that takes new connections). An
//!   integration has at most one serving row ([`CatalogTable::new`] refuses
//!   two), so there is never a choice to make.
//! - **Part of** another integration: a row whose `part_of` names another
//!   integration on the same source is one endpoint of it, connected and
//!   called through that integration's connection and never listed alone.
//!
//! Text users see never names a source: [`Notice`]s carry the row's or the
//! source's `user_copy`, or nothing (the web words a default).

use crate::models::ConnectorId;
use crate::source::SourceId;
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::str::FromStr;

#[cfg(any(test, feature = "test-fakes"))]
pub mod fixture;
#[cfg(test)]
mod test;

/// A text value the catalog does not know.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{value}` is not a known {kind}")]
pub struct UnknownValue {
    kind: &'static str,
    value: String,
}

impl UnknownValue {
    fn new(kind: &'static str, value: &str) -> Self {
        Self {
            kind,
            value: value.to_owned(),
        }
    }
}

/// How a source, or one integration on it, is doing. The Postgres enum
/// `serving_status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ServingStatus {
    /// New connections go here; existing ones are active.
    Healthy,
    /// New connections go here, with the outage message; calls may fail, and
    /// connections are untouched.
    Degraded,
    /// No new connections; existing ones still work, with a nudge to
    /// reconnect through the serving row.
    Deprecating,
    /// No new connections; existing ones must reconnect.
    Deprecated,
}

impl ServingStatus {
    /// Every status.
    pub const ALL: [Self; 4] = [
        Self::Healthy,
        Self::Degraded,
        Self::Deprecating,
        Self::Deprecated,
    ];

    /// The database label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Deprecating => "deprecating",
            Self::Deprecated => "deprecated",
        }
    }

    /// Whether new connections may go to a row (or source) in this status.
    pub const fn serves_new(self) -> bool {
        matches!(self, Self::Healthy | Self::Degraded)
    }
}

impl FromStr for ServingStatus {
    type Err = UnknownValue;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| UnknownValue::new("serving status", value))
    }
}

impl fmt::Display for ServingStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A source's own id for an app: a provider id, a provider's named MCP
/// server (`provider/server`), an integration key, a toolkit, an app slug.
/// Only that source's adapter interprets it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceAppId(String);

/// An empty or padded source app id.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a source app id")]
pub struct InvalidSourceAppId(String);

impl SourceAppId {
    /// Accept a source's app id: non-empty, no surrounding whitespace.
    pub fn parse(value: &str) -> Result<Self, InvalidSourceAppId> {
        match !value.is_empty() && value.trim() == value {
            true => Ok(Self(value.to_owned())),
            false => Err(InvalidSourceAppId(value.to_owned())),
        }
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `unknown`: what a [`ServedBy`](crate::served::ServedBy) records for a
    /// source that handed it an id that isn't one, rather than failing the
    /// call it served.
    pub fn unknown() -> Self {
        Self("unknown".to_owned())
    }
}

/// An integration's id as a source's own id for it, where a source keeps
/// Macro's ids: an integration id is never empty nor padded.
impl From<&ConnectorId> for SourceAppId {
    fn from(integration: &ConnectorId) -> Self {
        Self(integration.as_str().to_owned())
    }
}

impl fmt::Display for SourceAppId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A named API or MCP server of an integration. Macro owns the names:
/// `api` (its REST API), `mcp` (its MCP tools), or a named MCP server.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EndpointName(String);

/// A string that is not an endpoint name.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not an endpoint name")]
pub struct InvalidEndpointName(String);

impl EndpointName {
    /// The integration's REST API.
    pub fn api() -> Self {
        Self("api".to_owned())
    }

    /// The integration's MCP tools.
    pub fn mcp() -> Self {
        Self("mcp".to_owned())
    }

    /// Accept an endpoint name: lowercase ASCII letters, digits, `_`, `-`.
    pub fn parse(value: &str) -> Result<Self, InvalidEndpointName> {
        let valid = !value.is_empty()
            && value.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '_'
                    || character == '-'
            });
        match valid {
            true => Ok(Self(value.to_owned())),
            false => Err(InvalidEndpointName(value.to_owned())),
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EndpointName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An app's or a server's icon: an absolute `https:` URL or an inline
/// `data:image/` URL, checked when made. Every app a source lists has one;
/// a source without the vendor's own picture gives a generated monogram.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Icon(String);

/// A string that is not an icon a connector may show.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("not an https or inline image URL")]
pub struct InvalidIcon;

impl Icon {
    /// Accept `url` as an icon: an absolute `https:` URL or an inline
    /// `data:image/` URL, surrounding whitespace trimmed.
    pub fn parse(url: &str) -> Result<Self, InvalidIcon> {
        let url = url.trim();
        let lower = url.to_ascii_lowercase();
        let https = lower.starts_with("https://")
            && url::Url::parse(url).is_ok_and(|parsed| parsed.host_str().is_some());
        let inline = lower.starts_with("data:image/") && url.contains(',');
        match https || inline {
            true => Ok(Self(url.to_owned())),
            false => Err(InvalidIcon),
        }
    }

    /// The URL.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Icon {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One app as its source's own catalog lists it, with the display data
/// browsing shows: input for checking Macro's catalog, never shown to users
/// as a source's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceApp {
    /// The source's id for it.
    pub id: SourceAppId,
    /// The endpoints a connection through it provides, by the source's
    /// names (renamed to Macro's by the row's `endpoints`).
    pub endpoints: BTreeSet<EndpointName>,
    /// Its display name, where the source has one (browsing falls back to
    /// the integration id in words).
    pub name: Option<String>,
    /// Its icon: the vendor's own where the source has it, else the
    /// source's monogram. Always present.
    pub icon: Icon,
    /// One line on what connecting it enables.
    pub description: Option<String>,
    /// Its categories, for browsing.
    pub categories: Vec<String>,
    /// The products a grant through it reaches, by display name, where the
    /// source lists several (Connect's Google: Drive, Docs, Sheets).
    pub products: Vec<String>,
}

impl SourceApp {
    /// An app with `endpoints` and `icon`, and no other display data.
    pub fn new(
        id: SourceAppId,
        endpoints: impl IntoIterator<Item = EndpointName>,
        icon: Icon,
    ) -> Self {
        Self {
            id,
            endpoints: endpoints.into_iter().collect(),
            name: None,
            icon,
            description: None,
            categories: Vec::new(),
            products: Vec::new(),
        }
    }

    /// The same app, reaching `products` (by display name).
    #[must_use]
    pub fn with_products(mut self, products: Vec<String>) -> Self {
        self.products = products;
        self
    }

    /// The same app, with the source's display name.
    #[must_use]
    pub fn named(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// The same app, with a description and categories.
    #[must_use]
    pub fn described(mut self, description: Option<String>, categories: Vec<String>) -> Self {
        self.description = description;
        self.categories = categories;
        self
    }

    /// What a connection to it would provide before one exists: MCP for any
    /// endpoint but the REST API, the API where it lists one, with the
    /// API's account naming and raw downloads where its source's API
    /// connections have them.
    pub fn surfaces(&self, api: crate::source::ApiTraits) -> crate::models::Surfaces {
        let rest = EndpointName::api();
        crate::models::Surfaces::new(
            self.endpoints.iter().any(|endpoint| *endpoint != rest),
            self.endpoints.contains(&rest),
        )
        .naming_account(api.names_account)
        .downloading(api.downloads)
    }

    /// Its icon as a connector shows it (checked when the app was made).
    pub fn shown_icon(&self) -> String {
        self.icon.as_str().to_owned()
    }
}

/// A `sources` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceState {
    /// The source.
    pub source: SourceId,
    /// How it is doing; it applies to every row on it.
    pub status: ServingStatus,
    /// What users are told; never names the source.
    pub user_copy: Option<String>,
    /// When the status last changed.
    pub status_since: DateTime<Utc>,
    /// Who changed it (an operator, `migration:<name>`).
    pub status_set_by: String,
}

impl SourceState {
    /// A healthy source with no copy, for tests and processes without the
    /// table's row.
    pub fn healthy(source: SourceId) -> Self {
        Self {
            source,
            status: ServingStatus::Healthy,
            user_copy: None,
            status_since: DateTime::<Utc>::UNIX_EPOCH,
            status_set_by: "default".to_owned(),
        }
    }

    /// The same source in `status`.
    #[must_use]
    pub fn with_status(mut self, status: ServingStatus) -> Self {
        self.status = status;
        self
    }

    /// The same source with `copy` for users.
    #[must_use]
    pub fn with_copy(mut self, copy: &str) -> Self {
        self.user_copy = Some(copy.to_owned());
        self
    }
}

/// An `integration_apps` row: what users call an integration, whatever
/// serves it. Browsing shows it over its source's display data, and catalog
/// search matches its name and description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrationApp {
    /// Macro's id for the integration.
    pub id: ConnectorId,
    /// What users call it.
    pub name: String,
    /// One line on what connecting it reaches.
    pub description: Option<String>,
    /// Its icon, where Macro sets one over its source's.
    pub icon: Option<Icon>,
    /// When it was last set.
    pub set_at: DateTime<Utc>,
    /// Who set it.
    pub set_by: String,
}

impl IntegrationApp {
    /// `id` named `name`, with no description or icon.
    pub fn named(id: ConnectorId, name: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            description: None,
            icon: None,
            set_at: DateTime::<Utc>::UNIX_EPOCH,
            set_by: "test".to_owned(),
        }
    }

    /// The same app, described.
    #[must_use]
    pub fn described(mut self, description: &str) -> Self {
        self.description = Some(description.to_owned());
        self
    }
}

/// An `integration_sources` row: one integration × one source that can
/// serve it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrationRow {
    /// Macro's id for the integration, stable forever.
    pub integration: ConnectorId,
    /// The source.
    pub source: SourceId,
    /// The source's id for the app.
    pub source_app: SourceAppId,
    /// How this integration is doing on this source.
    pub status: ServingStatus,
    /// What users are told; never names the source.
    pub user_copy: Option<String>,
    /// Another integration on the same source this one is an endpoint of:
    /// connected and called through that integration's connection, never
    /// listed alone.
    pub part_of: Option<ConnectorId>,
    /// Macro endpoint name → the source's name, where they differ.
    pub endpoints: BTreeMap<EndpointName, String>,
    /// When the status last changed.
    pub status_since: DateTime<Utc>,
    /// Who changed it.
    pub status_set_by: String,
}

impl IntegrationRow {
    /// A healthy row with no copy, parent or renames.
    pub fn healthy(integration: ConnectorId, source: SourceId, source_app: SourceAppId) -> Self {
        Self {
            integration,
            source,
            source_app,
            status: ServingStatus::Healthy,
            user_copy: None,
            part_of: None,
            endpoints: BTreeMap::new(),
            status_since: DateTime::<Utc>::UNIX_EPOCH,
            status_set_by: "test".to_owned(),
        }
    }

    /// The same row in `status`.
    #[must_use]
    pub fn with_status(mut self, status: ServingStatus) -> Self {
        self.status = status;
        self
    }

    /// The same row with `copy` for users.
    #[must_use]
    pub fn with_copy(mut self, copy: &str) -> Self {
        self.user_copy = Some(copy.to_owned());
        self
    }

    /// The same row as an endpoint of `parent`.
    #[must_use]
    pub fn part_of(mut self, parent: ConnectorId) -> Self {
        self.part_of = Some(parent);
        self
    }

    /// The source's name for a Macro endpoint of this integration.
    pub fn source_endpoint<'a>(&'a self, endpoint: &'a EndpointName) -> &'a str {
        self.endpoints
            .get(endpoint)
            .map_or(endpoint.as_str(), String::as_str)
    }
}

/// Why rows read from the database break the catalog's rules. The
/// database enforces them too; the in-memory check is the backstop for a
/// hand-edited table.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CatalogInvalid {
    /// Two rows for one integration on one source.
    #[error("{integration} has two rows on {on}")]
    DuplicateRow {
        /// The integration.
        integration: ConnectorId,
        /// The source.
        on: SourceId,
    },
    /// Two integrations claim one source app.
    #[error("{on} app {source_app} backs both {first} and {second}")]
    SharedSourceApp {
        /// The source.
        on: SourceId,
        /// Its app.
        source_app: SourceAppId,
        /// One integration.
        first: ConnectorId,
        /// The other.
        second: ConnectorId,
    },
    /// Two serving rows of one integration.
    #[error("{integration} has two serving rows, on {first} and {second}")]
    TwoServing {
        /// The integration.
        integration: ConnectorId,
        /// One serving row's source.
        first: SourceId,
        /// The other's.
        second: SourceId,
    },
    /// A row is an endpoint of itself.
    #[error("{integration} on {on} is part of itself")]
    PartOfItself {
        /// The integration.
        integration: ConnectorId,
        /// The source.
        on: SourceId,
    },
    /// A row is an endpoint of an integration with no row on its source.
    #[error("{integration} on {on} is part of {part_of}, which has no row there")]
    PartOfMissing {
        /// The integration.
        integration: ConnectorId,
        /// The source.
        on: SourceId,
        /// The integration it names.
        part_of: ConnectorId,
    },
}

/// The `sources`, `integration_sources` and `integration_apps` tables,
/// checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogTable {
    sources: BTreeMap<SourceId, SourceState>,
    rows: Vec<IntegrationRow>,
    apps: BTreeMap<ConnectorId, IntegrationApp>,
    by_integration: BTreeMap<ConnectorId, Vec<usize>>,
    by_source_app: HashMap<(SourceId, SourceAppId), usize>,
}

impl CatalogTable {
    /// The tables, refusing rows that break the catalog's rules: no two rows
    /// of one integration on one source, no source app backing two
    /// integrations, at most one serving row (healthy or degraded) per
    /// integration, and every `part_of` naming another integration with a
    /// row on the same source. A source with no `sources` row counts as
    /// healthy.
    pub fn new(
        sources: impl IntoIterator<Item = SourceState>,
        rows: impl IntoIterator<Item = IntegrationRow>,
    ) -> Result<Self, CatalogInvalid> {
        let sources: BTreeMap<SourceId, SourceState> = sources
            .into_iter()
            .map(|state| (state.source, state))
            .collect();
        let rows: Vec<IntegrationRow> = rows.into_iter().collect();

        let mut by_integration: BTreeMap<ConnectorId, Vec<usize>> = BTreeMap::new();
        let mut by_source_app: HashMap<(SourceId, SourceAppId), usize> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let siblings = by_integration.entry(row.integration.clone()).or_default();
            for &sibling in siblings.iter() {
                let other = &rows[sibling];
                if other.source == row.source {
                    return Err(CatalogInvalid::DuplicateRow {
                        integration: row.integration.clone(),
                        on: row.source,
                    });
                }
                if other.status.serves_new() && row.status.serves_new() {
                    return Err(CatalogInvalid::TwoServing {
                        integration: row.integration.clone(),
                        first: other.source,
                        second: row.source,
                    });
                }
            }
            siblings.push(index);

            let key = (row.source, row.source_app.clone());
            if let Some(&other) = by_source_app.get(&key) {
                return Err(CatalogInvalid::SharedSourceApp {
                    on: row.source,
                    source_app: row.source_app.clone(),
                    first: rows[other].integration.clone(),
                    second: row.integration.clone(),
                });
            }
            by_source_app.insert(key, index);
        }

        for row in &rows {
            let Some(parent) = &row.part_of else {
                continue;
            };
            if *parent == row.integration {
                return Err(CatalogInvalid::PartOfItself {
                    integration: row.integration.clone(),
                    on: row.source,
                });
            }
            let present = by_integration
                .get(parent)
                .is_some_and(|indexes| indexes.iter().any(|&at| rows[at].source == row.source));
            if !present {
                return Err(CatalogInvalid::PartOfMissing {
                    integration: row.integration.clone(),
                    on: row.source,
                    part_of: parent.clone(),
                });
            }
        }

        Ok(Self {
            sources,
            rows,
            apps: BTreeMap::new(),
            by_integration,
            by_source_app,
        })
    }

    /// The same tables with `apps` as the integrations' names. An app may
    /// name an integration with no row (nothing lists it), and a row's
    /// integration may have no app (browsing names it from its source).
    #[must_use]
    pub fn with_apps(mut self, apps: impl IntoIterator<Item = IntegrationApp>) -> Self {
        self.apps = apps.into_iter().map(|app| (app.id.clone(), app)).collect();
        self
    }

    /// What users call `integration`, where the catalog names it.
    pub fn app(&self, integration: &ConnectorId) -> Option<&IntegrationApp> {
        self.apps.get(integration)
    }

    /// Every `integration_apps` row, in id order.
    pub fn apps(&self) -> impl Iterator<Item = &IntegrationApp> {
        self.apps.values()
    }

    /// Every row, in the order read.
    pub fn rows(&self) -> &[IntegrationRow] {
        &self.rows
    }

    /// Every `sources` row.
    pub fn sources(&self) -> impl Iterator<Item = &SourceState> {
        self.sources.values()
    }

    /// How `source` is doing; healthy when it has no row.
    pub fn source_status(&self, source: SourceId) -> ServingStatus {
        self.sources
            .get(&source)
            .map_or(ServingStatus::Healthy, |state| state.status)
    }

    /// Whether `source` is retired: deprecated as a whole. Its connections
    /// are not listed, counted or offered; the apps a user held there are
    /// listed apart, as apps to connect again
    /// ([`ConnectionManagementService::previous`](crate::service::ConnectionManagementService::previous)).
    pub fn retired(&self, source: SourceId) -> bool {
        self.source_status(source) == ServingStatus::Deprecated
    }

    /// The integration a user connects to reach `integration`: the one it is
    /// an endpoint of, else itself.
    pub fn connected_through<'a>(&'a self, integration: &'a ConnectorId) -> &'a ConnectorId {
        self.part_of(integration).unwrap_or(integration)
    }

    /// The source's copy for users, if any.
    pub fn source_copy(&self, source: SourceId) -> Option<&str> {
        self.sources
            .get(&source)
            .and_then(|state| state.user_copy.as_deref())
    }

    /// Every integration with a row, in id order.
    pub fn integrations(&self) -> impl Iterator<Item = &ConnectorId> {
        self.by_integration.keys()
    }

    /// Every row of `integration`.
    pub fn rows_of<'a>(
        &'a self,
        integration: &ConnectorId,
    ) -> impl Iterator<Item = &'a IntegrationRow> + 'a {
        self.by_integration
            .get(integration)
            .into_iter()
            .flatten()
            .map(|&index| &self.rows[index])
    }

    /// The row of `integration` on `source`, whatever its status.
    pub fn row(&self, integration: &ConnectorId, source: SourceId) -> Option<&IntegrationRow> {
        self.rows_of(integration).find(|row| row.source == source)
    }

    /// The row a source app backs: what a connection held at `source` to
    /// `source_app` resolves through.
    pub fn row_of_source_app(
        &self,
        source: SourceId,
        source_app: &SourceAppId,
    ) -> Option<&IntegrationRow> {
        self.by_source_app
            .get(&(source, source_app.clone()))
            .map(|&index| &self.rows[index])
    }

    /// The integration `integration` is an endpoint of, if any: the
    /// `part_of` of its rows (every row of a product names its parent).
    pub fn part_of(&self, integration: &ConnectorId) -> Option<&ConnectorId> {
        self.rows_of(integration)
            .find_map(|row| row.part_of.as_ref())
    }

    /// The row new connections to `integration` go to: its serving row,
    /// while its source takes new connections.
    pub fn serving(&self, integration: &ConnectorId) -> Option<&IntegrationRow> {
        self.rows_of(integration)
            .find(|row| row.status.serves_new() && self.source_status(row.source).serves_new())
    }

    /// The row of `integration` that changed last.
    pub fn latest(&self, integration: &ConnectorId) -> Option<&IntegrationRow> {
        self.rows_of(integration)
            .max_by_key(|row| (row.status_since, row.source))
    }

    /// The outage notice of a serving `row`, when it or its source is
    /// degraded.
    pub fn outage(&self, row: &IntegrationRow) -> Option<Notice> {
        let degraded = row.status == ServingStatus::Degraded
            || self.source_status(row.source) == ServingStatus::Degraded;
        degraded.then(|| Notice {
            kind: NoticeKind::Outage,
            message: row
                .user_copy
                .clone()
                .filter(|_| row.status == ServingStatus::Degraded)
                .or_else(|| self.source_copy(row.source).map(str::to_owned)),
        })
    }

    /// Whether a connection through `row` must be made again: its row or
    /// its source is deprecated.
    pub fn must_reconnect(&self, row: &IntegrationRow) -> bool {
        row.status == ServingStatus::Deprecated
            || self.source_status(row.source) == ServingStatus::Deprecated
    }

    /// What an existing connection resolving through `row` shows, derived
    /// from the pair (the row's status, its source's status), not from the
    /// worse of the two: a degraded source under a deprecating row shows
    /// both the outage and the nudge.
    pub fn notices(&self, row: &IntegrationRow) -> Vec<Notice> {
        let source_status = self.source_status(row.source);
        let copy = |status: ServingStatus| match row.status == status {
            true => row.user_copy.clone(),
            false => self.source_copy(row.source).map(str::to_owned),
        };

        if self.must_reconnect(row) {
            return vec![Notice {
                kind: NoticeKind::MustReconnect,
                message: copy(ServingStatus::Deprecated),
            }];
        }

        let mut notices = Vec::new();
        if row.status == ServingStatus::Degraded || source_status == ServingStatus::Degraded {
            notices.push(Notice {
                kind: NoticeKind::Outage,
                message: copy(ServingStatus::Degraded),
            });
        }
        let deprecating =
            row.status == ServingStatus::Deprecating || source_status == ServingStatus::Deprecating;
        let elsewhere = self
            .serving(&row.integration)
            .is_some_and(|serving| serving.source != row.source);
        if deprecating && elsewhere {
            notices.push(Notice {
                kind: NoticeKind::UpgradeAvailable,
                message: copy(ServingStatus::Deprecating),
            });
        }
        notices
    }

    /// What the catalog entry for `integration` offers.
    pub fn offer(&self, integration: &ConnectorId) -> Offer<'_> {
        if let Some(row) = self.serving(integration) {
            let notice = self.outage(row);
            return Offer::Connectable { row, notice };
        }

        // Listed but not connectable: the copy of the row that changed last.
        match self.latest(integration) {
            None => Offer::Unlisted,
            Some(row) => Offer::NotOffered {
                row,
                notice: Notice {
                    kind: NoticeKind::Unavailable,
                    message: row
                        .user_copy
                        .clone()
                        .or_else(|| self.source_copy(row.source).map(str::to_owned)),
                },
            },
        }
    }
}

/// What a notice on a connection or a catalog entry says, by kind. The text
/// is the row's or source's copy, or the web's default for the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeKind {
    /// The integration or its source is degraded: calls may fail.
    Outage,
    /// The connection's row is deprecating: it works, and reconnecting moves
    /// it to the serving row.
    UpgradeAvailable,
    /// The connection's row or source is deprecated: it must reconnect.
    MustReconnect,
    /// A catalog entry with no serving row: listed, but not connectable.
    Unavailable,
}

/// A notice users see on a connection or a catalog entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What it says.
    pub kind: NoticeKind,
    /// The catalog's copy for it, if any; never names a source.
    pub message: Option<String>,
}

/// What the catalog offers for one integration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer<'a> {
    /// No row of it: it is not in the catalog.
    Unlisted,
    /// New connections go to `row`, with an outage notice when it or its
    /// source is degraded.
    Connectable {
        /// The serving row.
        row: &'a IntegrationRow,
        /// The outage notice, if any.
        notice: Option<Notice>,
    },
    /// Listed, but no row takes new connections.
    NotOffered {
        /// The row that changed last, which the entry is shown through.
        row: &'a IntegrationRow,
        /// Why, for users.
        notice: Notice,
    },
}
