//! The rules: which connection counts for each app, and what it may be used
//! for. This is the only code that applies them; everything else asks it.
//!
//! | App | `connect-v2` off | `connect-v2` on |
//! |---|---|---|
//! | GitHub | the account link | the account link |
//! | An app Nango serves over the connector (default Slack, HubSpot) | native if overlaid, else Pipedream | Nango |
//! | Any other app the connector serves | native if overlaid, else Pipedream | the connector |
//! | An app only Nango serves among these (default Microsoft Teams) | native if overlaid, else Pipedream | Nango |
//! | An overlaid app neither serves | native | nothing |
//! | Any other catalog app | Pipedream | nothing |
//! | A server added by URL | its own row | its own row |
//!
//! Flag off is the table without the connector or Nango: Pipedream's
//! catalog, the native MCP overlays (`mcp_overlays`), the GitHub link and
//! servers added by URL. Flag on, the only app sources are the connector
//! service, Nango Cloud and Macro's own OAuth apps (in this crate, the GitHub
//! link; Gmail, Google Calendar and Outlook are synced outside it), plus the
//! user's own servers by URL. Pipedream is not read with the flag on, and
//! neither the connector nor Nango is read with it off ([`reads`]), so each
//! side's connections stay where they are and turning the flag back gives
//! them back.
//!
//! Nango's allowlist is static config ([`NangoApps`]), each app over or
//! under the connector. Nango is read only with the flag on ([`reads`]),
//! like the connector.
//!
//! A connection through any other source is ignored (rule 1), a disabled one
//! is not connected (2), an app gets at most one answer (3), `slack_v2` is
//! `slack` (4), a native row is an app only at that app's overlay URL (5),
//! API access comes from the counted connection when its source provides an
//! API for the app (6), and a failed flag read is off (9).

use crate::catalog::{ConnectorSupport, NangoApps, NangoPrecedence, Overlays};
use crate::models::{
    ApiHandle, ConnectorId, ConnectorKey, McpConnections, McpHandle, Resolved, Sought, Status,
    Surfaces,
};
use crate::ports::{GrantState, SourceConnection, SourceKind};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::BTreeMap;

#[cfg(test)]
mod test;

/// The ConnectV2 rollout flag (`connect-v2`), as the rules see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectV2Flag {
    On,
    Off,
}

impl ConnectV2Flag {
    /// The flag from a read of it. A failed read is off (rule 9): nobody is
    /// moved onto the connector, or off Pipedream, by an outage.
    pub(crate) fn from_read(read: Result<bool, rootcause::Report>) -> Self {
        match read {
            Ok(true) => Self::On,
            Ok(false) => Self::Off,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the ConnectV2 rollout flag; counting it as off");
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
/// `connector` must cover every app among `connections`: an app missing from
/// it is one the connector does not serve.
pub(crate) fn resolve<Server>(
    user: &MacroUserIdStr<'static>,
    flag: ConnectV2Flag,
    overlays: &Overlays,
    connector: &ConnectorSupport,
    nango: &NangoApps,
    connections: Vec<SourceConnection<Server>>,
) -> Resolution<Server> {
    // Keep each key's best connection from the source that counts for it.
    // A BTreeMap so the answer's order never depends on the input's.
    let mut counted: BTreeMap<ConnectorKey, (Status, SourceConnection<Server>)> = BTreeMap::new();
    for connection in connections {
        for key in identify(&connection, overlays) {
            let counts = match &key {
                ConnectorKey::App(app) => {
                    Some(connection.source) == counted_source(app, flag, overlays, connector, nango)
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
/// `None` when nothing serves it for this user.
pub(crate) fn counted_source(
    app: &ConnectorId,
    flag: ConnectV2Flag,
    overlays: &Overlays,
    connector: &ConnectorSupport,
    nango: &NangoApps,
) -> Option<SourceKind> {
    if *app == ConnectorId::github() {
        return Some(SourceKind::GithubLink);
    }

    match flag {
        ConnectV2Flag::Off if overlays.is_overlaid(app) => Some(SourceKind::Native),
        ConnectV2Flag::Off => Some(SourceKind::Pipedream),
        ConnectV2Flag::On => match (nango.precedence(app), connector.surfaces(app).is_some()) {
            (Some(NangoPrecedence::OverConnector), _) => Some(SourceKind::Nango),
            (_, true) => Some(SourceKind::ConnectV2),
            (Some(NangoPrecedence::UnderConnector), false) => Some(SourceKind::Nango),
            (None, false) => None,
        },
    }
}

/// Whether `source` is read at all for a user under `flag`: with it off the
/// connector's and Nango's connections are not, with it on Pipedream's are
/// not. None is deleted, so turning the flag back gives them back.
pub(crate) fn reads(source: SourceKind, flag: ConnectV2Flag) -> bool {
    match (source, flag) {
        (SourceKind::ConnectV2 | SourceKind::Nango, ConnectV2Flag::Off)
        | (SourceKind::Pipedream, ConnectV2Flag::On) => false,
        (SourceKind::Native | SourceKind::GithubLink, _)
        | (SourceKind::Pipedream, ConnectV2Flag::Off)
        | (SourceKind::ConnectV2 | SourceKind::Nango, ConnectV2Flag::On) => true,
    }
}

/// Whether a connection held by `source` can count for `sought`, whatever the
/// flag and the overlay table say: the table above, read by column.
pub(crate) fn can_count(source: SourceKind, sought: Sought<'_>) -> bool {
    match (source, sought) {
        (SourceKind::Native, _) => true,
        (SourceKind::GithubLink, Sought::App(app)) => *app == ConnectorId::github(),
        (SourceKind::Pipedream | SourceKind::ConnectV2 | SourceKind::Nango, Sought::App(_)) => true,
        (
            SourceKind::GithubLink
            | SourceKind::Pipedream
            | SourceKind::ConnectV2
            | SourceKind::Nango,
            Sought::Servers,
        ) => false,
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

/// Whether `source` provides an API for `app` (rule 6): Pipedream and Nango
/// (its proxy) for every app, the connector where its catalog lists API
/// access, native servers and the GitHub link never.
fn source_provides_api(
    source: SourceKind,
    app: &ConnectorId,
    connector: &ConnectorSupport,
) -> bool {
    match source {
        SourceKind::Pipedream | SourceKind::Nango => true,
        SourceKind::ConnectV2 => connector
            .surfaces(app)
            .is_some_and(|surfaces| surfaces.api()),
        SourceKind::Native | SourceKind::GithubLink => false,
    }
}
