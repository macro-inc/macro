//! The rules: which connection counts for each app, and what it may be used
//! for. This is the only code that applies them; everything else asks it.
//!
//! | App | Counted connection |
//! |---|---|
//! | GitHub | the account link |
//! | An app the connector serves (Slack included) | the connector |
//! | Any other app, overlaid or not | nothing |
//! | A server added by URL | its own row |
//!
//! The only app sources are the connector service and Macro's own OAuth
//! apps (in this crate, the GitHub link; Gmail, Google Calendar and Outlook
//! are synced outside it), plus the user's own servers by URL. The native
//! MCP overlays (`mcp_overlays`) are read only to recognise a native row at
//! an overlaid app's server: it is that app (rule 5), which nothing native
//! serves any more, so it never shows as a server added by URL.
//!
//! A connection through any other source is ignored (rule 1), a disabled one
//! is not connected (2), an app gets at most one answer (3), `slack_v2` is
//! `slack` (4), a native row is an app only at that app's overlay URL (5),
//! and API access comes from the counted connection when its source provides
//! an API for the app (6).

use crate::catalog::{ConnectorSupport, Overlays};
use crate::models::{
    ApiHandle, ConnectorId, ConnectorKey, McpConnections, McpHandle, Resolved, Sought, Status,
    Surfaces,
};
use crate::ports::{GrantState, SourceConnection, SourceKind};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::BTreeMap;

#[cfg(test)]
mod test;

/// One user's answer: their MCP connections, and API access where their
/// counted connection provides it.
pub(crate) struct Resolution<Server> {
    pub(crate) mcp: McpConnections<Server>,
    pub(crate) api: Vec<ApiHandle>,
}

/// Apply the rules to every connection `user` holds in every source.
///
/// `connector` must cover every app among `connections`: an app missing from
/// it is one the connector does not serve.
pub(crate) fn resolve<Server>(
    user: &MacroUserIdStr<'static>,
    overlays: &Overlays,
    connector: &ConnectorSupport,
    connections: Vec<SourceConnection<Server>>,
) -> Resolution<Server> {
    // Keep each key's best connection from the source that counts for it.
    // A BTreeMap so the answer's order never depends on the input's.
    let mut counted: BTreeMap<ConnectorKey, (Status, SourceConnection<Server>)> = BTreeMap::new();
    for connection in connections {
        for key in identify(&connection, overlays) {
            let counts = match &key {
                ConnectorKey::App(app) => Some(connection.source) == counted_source(app, connector),
                ConnectorKey::Server(_) => connection.source == SourceKind::Native,
            };
            if !counts {
                continue;
            }

            let status = status(&key, &connection);
            let better = counted.get(&key).is_none_or(|(held_status, held)| {
                (rank(status), &connection.source_id) < (rank(*held_status), &held.source_id)
            });
            if better {
                counted.insert(key, (status, connection.clone()));
            }
        }
    }

    let mut resolved = Vec::with_capacity(counted.len());
    let mut api = Vec::new();
    for (key, (status, connection)) in counted {
        let provides_api = match &key {
            ConnectorKey::App(app) => {
                connection.api.is_some() && source_provides_api(connection.source, app, connector)
            }
            ConnectorKey::Server(_) => false,
        };
        let names_account = connection
            .api
            .as_ref()
            .is_some_and(|api| api.credential_identity().is_some());
        let downloads = connection
            .api
            .as_ref()
            .is_some_and(|api| api.downloads_bytes());
        let surfaces = Surfaces::new(connection.mcp.is_some(), provides_api)
            .naming_account(names_account)
            .downloading(downloads);

        let usable = status == Status::Connected;
        let mcp = match (&connection.mcp, usable) {
            (Some(mcp), true) => Some(McpHandle::new(
                key.clone(),
                connection.name.clone(),
                mcp.clone(),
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
            ));
        }

        resolved.push(Resolved {
            key,
            name: connection.name,
            status,
            surfaces,
            mcp,
            needs_more_access: connection.grant == GrantState::NeedsScope,
        });
    }

    Resolution {
        mcp: McpConnections::new(user.clone(), resolved),
        api,
    }
}

/// What a connection is to. A native row is an app only when its URL is
/// that app's overlay server (rule 5), and then it is every app overlaid at
/// that server, never also a server added by URL. A native row anywhere
/// else is a server added by URL.
pub fn identify<Server>(
    connection: &SourceConnection<Server>,
    overlays: &Overlays,
) -> Vec<ConnectorKey> {
    let (SourceKind::Native, ConnectorKey::Server(url)) = (&connection.source, &connection.key)
    else {
        return vec![connection.key.clone()];
    };

    let apps: Vec<_> = overlays
        .apps_at(url)
        .cloned()
        .map(ConnectorKey::App)
        .collect();
    if apps.is_empty() {
        vec![connection.key.clone()]
    } else {
        apps
    }
}

/// The one source whose connection counts for `app` (the table above), or
/// `None` when nothing serves it.
pub(crate) fn counted_source(
    app: &ConnectorId,
    connector: &ConnectorSupport,
) -> Option<SourceKind> {
    if *app == ConnectorId::github() {
        return Some(SourceKind::GithubLink);
    }

    connector
        .surfaces(app)
        .is_some()
        .then_some(SourceKind::ConnectV2)
}

/// Whether a connection held by `source` can count for `sought`, whatever the
/// connector serves: the table above, read by column.
pub(crate) fn can_count(source: SourceKind, sought: Sought<'_>) -> bool {
    match (source, sought) {
        (SourceKind::Native, Sought::Servers) | (SourceKind::ConnectV2, Sought::App(_)) => true,
        (SourceKind::GithubLink, Sought::App(app)) => *app == ConnectorId::github(),
        (SourceKind::Native, Sought::App(_))
        | (SourceKind::GithubLink | SourceKind::ConnectV2, Sought::Servers) => false,
    }
}

/// A counted connection's status. A server added by URL needs no grant to
/// be usable: some take anonymous requests, and dialing finds out. One
/// whose grant is known dead needs signing in again, as an app does.
fn status<Server>(key: &ConnectorKey, connection: &SourceConnection<Server>) -> Status {
    if !connection.enabled {
        return Status::Disabled;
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

/// Whether `source` provides an API for `app` (rule 6): the connector where
/// its catalog lists API access, native servers and the GitHub link never.
fn source_provides_api(
    source: SourceKind,
    app: &ConnectorId,
    connector: &ConnectorSupport,
) -> bool {
    match source {
        SourceKind::ConnectV2 => connector
            .surfaces(app)
            .is_some_and(|surfaces| surfaces.api()),
        SourceKind::Native | SourceKind::GithubLink => false,
    }
}
