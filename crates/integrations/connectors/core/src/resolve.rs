//! The rules: which connection counts for each app, and what it may be used
//! for. This is the only code that applies them; everything else asks it.
//!
//! | App | Flag off | Flag on, Connect serves it | Flag on, Connect does not |
//! |---|---|---|---|
//! | GitHub | the account link | the account link | the account link |
//! | An overlaid app | native | native | native |
//! | Slack (overlaid) | native | Connect | native |
//! | Any other catalog app | unavailable | Connect | unavailable |
//! | A server added by URL | its own row | its own row | its own row |
//!
//! A connection through any other source is ignored (rule 1), a disabled one
//! is not connected (2), an app gets at most one answer (3), `slack_v2` is
//! `slack` (4), a native row is an app only at that app's overlay URL (5),
//! API access comes from the counted connection when its source provides an
//! API for the app (6), and a failed flag read is off (9).

use crate::catalog::{ConnectSupport, Overlays};
use crate::models::{
    ApiHandle, ConnectorId, ConnectorKey, McpConnections, McpHandle, Resolved, Sought, Status,
    Surfaces,
};
use crate::ports::{GrantState, SourceConnection, SourceKind};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::BTreeMap;

#[cfg(test)]
mod test;

/// Overlaid apps the connector takes over for a user on its rollout when it
/// serves them; every other overlaid app stays native.
pub(crate) const CONNECTOR_OVERLAID_APPS: &[&str] = &["slack"];

/// The Macro Connect rollout flag, as the rules see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MacroConnectEnabledFlag {
    On,
    Off,
}

impl MacroConnectEnabledFlag {
    /// The flag from a read of it. A failed read is off (rule 9): nobody is
    /// moved onto Connect by an outage.
    pub(crate) fn from_read(read: Result<bool, rootcause::Report>) -> Self {
        match read {
            Ok(true) => Self::On,
            Ok(false) => Self::Off,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the Connect rollout flag; counting it as off");
                Self::Off
            }
        }
    }
}

/// One user's answer: their MCP connections, and API access where their
/// counted connection provides it.
pub(crate) struct Resolution<Server> {
    pub(crate) mcp: McpConnections<Server>,
    pub(crate) api: Vec<ApiHandle>,
}

/// Apply the rules to every connection `user` holds in every source.
///
/// `connect` must cover every app among `connections`: an app missing from
/// it is one Connect does not serve.
pub(crate) fn resolve<Server>(
    user: &MacroUserIdStr<'static>,
    macro_connect_enabled: MacroConnectEnabledFlag,
    overlays: &Overlays,
    connect: &ConnectSupport,
    connections: Vec<SourceConnection<Server>>,
) -> Resolution<Server> {
    // Keep each key's best connection from the source that counts for it.
    // A BTreeMap so the answer's order never depends on the input's.
    let mut counted: BTreeMap<ConnectorKey, (Status, SourceConnection<Server>)> = BTreeMap::new();
    for connection in connections {
        for key in identify(&connection, overlays) {
            let counts = match &key {
                ConnectorKey::App(app) => {
                    Some(connection.source)
                        == counted_source(app, macro_connect_enabled, overlays, connect)
                }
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
                connection.api.is_some() && source_provides_api(connection.source, app, connect)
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

/// The one source whose connection counts for `app` (the table above).
pub(crate) fn counted_source(
    app: &ConnectorId,
    macro_connect_enabled: MacroConnectEnabledFlag,
    overlays: &Overlays,
    connect: &ConnectSupport,
) -> Option<SourceKind> {
    // Macro's own integrations stay Macro's: the GitHub account link always,
    // and the overlaid apps Macro signs in to natively, except those the
    // connector takes over (`CONNECTOR_OVERLAID_APPS`).
    let on_connect =
        macro_connect_enabled == MacroConnectEnabledFlag::On && connect.surfaces(app).is_some();
    if *app == ConnectorId::github() {
        Some(SourceKind::GithubLink)
    } else if on_connect
        && (!overlays.is_overlaid(app) || CONNECTOR_OVERLAID_APPS.contains(&app.as_str()))
    {
        Some(SourceKind::Connect)
    } else if overlays.is_overlaid(app) {
        Some(SourceKind::Native)
    } else {
        None
    }
}

/// Whether a connection held by `source` can count for `sought`, whatever the
/// flag and the overlay table say: the table above, read by column.
pub(crate) fn can_count(source: SourceKind, sought: Sought<'_>) -> bool {
    match (source, sought) {
        (SourceKind::Native, _) => true,
        (SourceKind::GithubLink, Sought::App(app)) => *app == ConnectorId::github(),
        (SourceKind::Connect, Sought::App(_)) => true,
        (SourceKind::GithubLink | SourceKind::Connect, Sought::Servers) => false,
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
        (_, GrantState::Working) | (ConnectorKey::Server(_), GrantState::Missing) => {
            Status::Connected
        }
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
/// its catalog lists API access, native servers and the
/// GitHub link never.
fn source_provides_api(source: SourceKind, app: &ConnectorId, connect: &ConnectSupport) -> bool {
    match source {
        SourceKind::Connect => connect.surfaces(app).is_some_and(|surfaces| surfaces.api()),
        SourceKind::Native | SourceKind::GithubLink => false,
    }
}
