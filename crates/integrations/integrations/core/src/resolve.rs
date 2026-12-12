//! The rules: which connection counts for each app, and what it may be used
//! for. This is the only code that applies them; everything else asks it.
//!
//! The catalog's rows decide ([`crate::serving`]), the same for every user;
//! nothing here names a source.
//!
//! | A connection held at source S to its source app A | Counts as |
//! |---|---|
//! | S has a row for A | that row's integration, whatever the row's status |
//! | no row of S for any of its source apps, and S's store records its integration I | I, needing to be made again (a deprecated source's connection to a legacy product: the product's rows are gone) |
//! | no row of S for any of its source apps, and it is a server (its key is a URL) | a server added by URL |
//! | anything else | nothing: catalog drift, logged (`drift`); it lists as not connected where its integration is served |
//!
//! | Rule | What it means |
//! |---|---|
//! | Resolve | A held connection resolves through its own source's row, never moved: a connection at a deprecating row keeps working beside the serving row's (with a nudge, [`CatalogTable::notices`]). |
//! | Ties | Among one user's connections to one integration, the serving row's connection first (never a silent fall back to another while it exists), then the most usable, then by source and connection id, so the answer never depends on order. |
//! | Deprecated | A connection through a deprecated row or source is not usable (it needs reauth) and tells the user to reconnect. |
//! | Disabled | A disabled connection is not connected. |
//! | API | API access comes from the counted connection when its source provides an API for it. |
//! | Rows are complete | Every source app an existing connection holds has a row, or its store records its integration (a legacy product's rows were deleted), so a connection with neither is a bug to fix in the catalog, not a path. |

use crate::models::{
    ApiHandle, ConnectorId, ConnectorKey, McpConnections, McpHandle, Resolved, Status, Surfaces,
};
use crate::ports::GrantState;
use crate::served::{Actor, ConnectionRef};
use crate::serving::{CatalogTable, IntegrationRow, ServingStatus, SourceAppId};
use crate::source::{SourceConnection, SourceId};
use macro_user_id::user_id::MacroUserIdStr;
use std::borrow::Cow;
use std::collections::BTreeMap;

pub(crate) mod drift;
#[cfg(test)]
mod test;

/// A connection a user holds, with the source holding it.
pub(crate) struct Held<Server> {
    pub(crate) source: SourceId,
    pub(crate) connection: SourceConnection<Server>,
}

impl<Server> std::fmt::Debug for Held<Server> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Held")
            .field("source", &self.source)
            .field("connection", &self.connection)
            .finish()
    }
}

// Clone written out: a derive would require `Server: Clone`.
impl<Server> Clone for Held<Server> {
    fn clone(&self) -> Self {
        Self {
            source: self.source,
            connection: self.connection.clone(),
        }
    }
}

/// What one resolved key went through: the source holding its connection,
/// and the row it resolved through (`None` for a server added by URL).
#[derive(Clone, Debug)]
pub(crate) struct Through {
    pub(crate) source: SourceId,
    pub(crate) row: Option<IntegrationRow>,
}

/// One user's answer: their MCP connections, API access where their
/// counted connection provides it, and what each key resolved through.
pub(crate) struct Resolution<Server> {
    pub(crate) mcp: McpConnections<Server>,
    pub(crate) api: Vec<ApiHandle>,
    pub(crate) through: BTreeMap<ConnectorKey, Through>,
}

/// A key a connection is to, with the row it resolves through, or none
/// (it does not count unless it is a server added by URL). The row is the
/// catalog's, or one made up for a connection whose rows are gone
/// ([`gone`]).
pub(crate) type Identified<'a> = (ConnectorKey, Option<Cow<'a, IntegrationRow>>);

/// What a connection held at `source` is to, each key with the row it
/// resolves through:
///
/// - every integration whose row backs one of its source apps;
/// - else the integration its store records, through a deprecated row
///   made up for it ([`gone`]);
/// - else, for a server, the server itself: a server added by URL;
/// - else its own key, with no row: it does not count.
pub(crate) fn identify<'a, Server>(
    table: &'a CatalogTable,
    source: SourceId,
    connection: &SourceConnection<Server>,
) -> Vec<Identified<'a>> {
    let mut seen: Vec<Identified<'a>> = Vec::new();
    for app in &connection.apps {
        if let Some(row) = table.row_of_source_app(source, app) {
            let key = ConnectorKey::App(row.integration.clone());
            if !seen.iter().any(|(held, _)| *held == key) {
                seen.push((key, Some(Cow::Borrowed(row))));
            }
        }
    }
    if seen.is_empty()
        && let Some(integration) = &connection.integration
    {
        seen.push((
            ConnectorKey::App(integration.clone()),
            Some(Cow::Owned(gone(source, integration, connection))),
        ));
    }
    if seen.is_empty() {
        seen.push((connection.key.clone(), None));
    }
    seen
}

/// The row a connection to `integration` held at `source` resolves
/// through when the catalog has none of its source apps any more (a legacy
/// product's rows were deleted): deprecated, so it lists as must-reconnect
/// under its integration and is never dialed.
fn gone<Server>(
    source: SourceId,
    integration: &ConnectorId,
    connection: &SourceConnection<Server>,
) -> IntegrationRow {
    let source_app = connection
        .apps
        .first()
        .cloned()
        .unwrap_or_else(|| SourceAppId::from(integration));
    IntegrationRow {
        status_set_by: "gone".to_owned(),
        ..IntegrationRow::healthy(integration.clone(), source, source_app)
            .with_status(ServingStatus::Deprecated)
    }
}

/// Whether a connection identified as `key` through `row` counts.
fn counts(key: &ConnectorKey, row: Option<&Cow<'_, IntegrationRow>>) -> bool {
    row.is_some() || matches!(key, ConnectorKey::Server(_))
}

/// A counted connection waiting to be compared with the others to its key.
struct Candidate<'a, Server> {
    order: (bool, u8, SourceId, ConnectionRef),
    status: Status,
    row: Option<Cow<'a, IntegrationRow>>,
    held: Held<Server>,
}

/// Apply the rules to every connection `user` holds in the sources read for
/// them; every handle in the answer records its calls as made by `actor`.
pub(crate) fn resolve<Server>(
    user: &MacroUserIdStr<'static>,
    actor: &Actor,
    table: &CatalogTable,
    connections: Vec<Held<Server>>,
) -> Resolution<Server> {
    // Keep each key's best connection. A BTreeMap so the answer's order
    // never depends on the input's.
    let mut counted: BTreeMap<ConnectorKey, Candidate<'_, Server>> = BTreeMap::new();
    for held in connections {
        let identified = identify(table, held.source, &held.connection);
        if !identified
            .iter()
            .any(|(key, row)| counts(key, row.as_ref()))
        {
            drift::note(held.source, &held.connection);
        }
        for (key, row) in identified {
            if !counts(&key, row.as_ref()) {
                continue;
            }
            let status = status(
                &key,
                &held.connection,
                row.as_ref().is_some_and(|row| table.must_reconnect(row)),
            );
            let serving = row.as_ref().is_none_or(|row| {
                table
                    .serving(&row.integration)
                    .is_some_and(|serving| serving.source == row.source)
            });
            let order = (
                !serving,
                rank(status),
                held.source,
                held.connection.id.clone(),
            );
            let better = counted.get(&key).is_none_or(|kept| order < kept.order);
            if better {
                counted.insert(
                    key,
                    Candidate {
                        order,
                        status,
                        row,
                        held: held.clone(),
                    },
                );
            }
        }
    }

    let mut resolved = Vec::with_capacity(counted.len());
    let mut api = Vec::new();
    let mut through = BTreeMap::new();
    for (key, candidate) in counted {
        let Candidate {
            status, row, held, ..
        } = candidate;
        let Held { source, connection } = held;
        let provides_api = matches!(key, ConnectorKey::App(_)) && connection.api.is_some();
        let traits = connection
            .api
            .as_ref()
            .map(|api| (api.traits().identity.is_some(), api.traits().downloads))
            .unwrap_or_default();
        let surfaces = Surfaces::new(connection.mcp.is_some(), provides_api)
            .naming_account(traits.0)
            .downloading(traits.1);

        let usable = status == Status::Connected;
        let mcp = match (&connection.mcp, usable) {
            (Some(mcp), true) => Some(McpHandle::new(
                key.clone(),
                connection.name.clone(),
                mcp.clone(),
                user.clone(),
                actor.clone(),
            )),
            _ => None,
        };
        if let (ConnectorKey::App(app), Some(connection_api), true) =
            (&key, &connection.api, usable && provides_api)
        {
            api.push(ApiHandle::new(
                user.clone(),
                app.clone(),
                connection_api.clone(),
                actor.clone(),
            ));
        }

        through.insert(
            key.clone(),
            Through {
                source,
                row: row.map(Cow::into_owned),
            },
        );
        resolved.push(Resolved {
            key,
            name: connection.name,
            status,
            surfaces,
            mcp,
            needs_more_access: connection.grant == GrantState::NeedsScope,
            auth: connection.auth,
        });
    }

    Resolution {
        mcp: McpConnections::new(user.clone(), resolved),
        api,
        through,
    }
}

/// The user's API access to `app` among `api` (a resolution's): the
/// counted connection's to `app`.
pub(crate) fn api_access(api: Vec<ApiHandle>, app: &ConnectorId) -> Option<ApiHandle> {
    api.into_iter().find(|handle| handle.app() == app)
}

/// A counted connection's status. A server added by URL needs no grant to
/// be usable: some take anonymous requests, and dialing finds out. One
/// whose grant is known dead needs signing in again, as an app does, and so
/// does one through a deprecated row or source.
fn status<Server>(
    key: &ConnectorKey,
    connection: &SourceConnection<Server>,
    must_reconnect: bool,
) -> Status {
    if !connection.enabled {
        return Status::Disabled;
    }
    if must_reconnect {
        return Status::NeedsReauth;
    }

    match (key, connection.grant) {
        (_, GrantState::Working | GrantState::NeedsScope)
        | (ConnectorKey::Server(_), GrantState::Missing) => Status::Connected,
        (_, GrantState::Dead) | (ConnectorKey::App(_), GrantState::Missing) => Status::NeedsReauth,
    }
}

/// Which of two connections to one key wins: the most usable.
fn rank(status: Status) -> u8 {
    match status {
        Status::Connected => 0,
        Status::NeedsReauth => 1,
        Status::Disabled => 2,
        Status::NotConnected => 3,
    }
}
