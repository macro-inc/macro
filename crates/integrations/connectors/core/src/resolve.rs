//! The rules: which connection counts for each app, and what it may be used
//! for. This is the only code that applies them; everything else asks it.
//!
//! | App | `connect-v2` off | `connect-v2` on |
//! |---|---|---|
//! | GitHub | the account link | the account link |
//! | Any other app the connector serves | native if overlaid, else Pipedream | the connector |
//! | An app Nango serves and the connector doesn't | native if overlaid, else Pipedream | Nango |
//! | An app only Composio serves among these | native if overlaid, else Pipedream | Composio |
//! | An overlaid app neither serves | native | nothing |
//! | Any other catalog app | Pipedream | nothing |
//! | A server added by URL | its own row | its own row |
//! | A native row at an overlay's address | that app | a server added by URL |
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
//! Nango's apps are its environment's integrations, read from Nango
//! ([`NangoApps`]), and it has its own rollout flag (`nango`): it counts, and
//! is read ([`reads`]), only for a user with both `connect-v2` and `nango`
//! on. For anyone else the rules see no Nango apps
//! ([`Rollout::nango_apps`]).
//!
//! Composio is the other hosted source: its apps are the project's enabled
//! auth configs, read from Composio ([`ComposioApps`]), and it has its own
//! rollout flag (`composio`), counting only beside `connect-v2`. No app is
//! served by two sources: Composio is last in
//! [`SOURCE_PRECEDENCE`](crate::catalog::SOURCE_PRECEDENCE) (Macro's own,
//! the connector, Nango, Composio), so it counts only for an app none of the
//! others serves ([`counted_source`]).
//!
//! Flag on, a connection the user made straight to a vendor's own MCP server
//! (a native overlay) keeps working: it is a server added by URL, as it would
//! be if its overlay were deleted, so it lists and its tools run. It is not
//! the app: the app counts only through the connector, and connecting the
//! app goes there ([`counted_source`]).
//!
//! A connection through any other source is ignored (rule 1), a disabled one
//! is not connected (2), an app gets at most one answer (3), `slack_v2` is
//! `slack` (4), a native row is an app only at that app's overlay URL, and only with the
//! flag off (5),
//! API access comes from the counted connection when its source provides an
//! API for the app (6), a failed flag read is off (9), and with the flag on
//! API access to an app the connector serves as one of a provider's
//! products (Google Drive, Google's `drive`) comes from the connection to
//! that provider (10), as do its holders and a connect to it.

use crate::catalog::{ComposioApps, ConnectorSupport, NangoApps, Overlays, preferred_source};
use crate::models::{
    ApiHandle, ConnectorId, ConnectorKey, McpConnections, McpHandle, Provider, Resolved, Sought,
    Status, Surfaces,
};
use crate::ports::{GrantState, RolloutFlags, SourceConnection, SourceKind};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::BTreeMap;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The ConnectV2 rollout flag (`connect-v2`), as the rules see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectV2Flag {
    On,
    Off,
}

/// The Nango rollout flag (`nango`), as the rules see it: on only for a user
/// on `connect-v2` too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NangoFlag {
    On,
    Off,
}

/// The Composio rollout flag (`composio`), as the rules see it: on only for
/// a user on `connect-v2` too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComposioFlag {
    On,
    Off,
}

/// A user's rollout flags, as the rules see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rollout {
    pub(crate) flag: ConnectV2Flag,
    pub(crate) nango: NangoFlag,
    pub(crate) composio: ComposioFlag,
}

impl Rollout {
    /// The flags from a read of them. A failed read is both off (rule 9):
    /// nobody is moved onto the connector or Nango, or off Pipedream, by an
    /// outage. `nango` or `composio` without `connect-v2` is off.
    pub(crate) fn from_read(read: Result<RolloutFlags, rootcause::Report>) -> Self {
        let flags = read.unwrap_or_else(|error| {
            tracing::warn!(error = ?error, "could not read the rollout flags; counting them as off");
            RolloutFlags::default()
        });
        let flag = match flags.connect_v2 {
            true => ConnectV2Flag::On,
            false => ConnectV2Flag::Off,
        };
        let nango = match (flag, flags.nango) {
            (ConnectV2Flag::On, true) => NangoFlag::On,
            _ => NangoFlag::Off,
        };
        let composio = match (flag, flags.composio) {
            (ConnectV2Flag::On, true) => ComposioFlag::On,
            _ => ComposioFlag::Off,
        };
        Self {
            flag,
            nango,
            composio,
        }
    }

    /// Nango's apps as the rules use them for this user: all of
    /// `configured` with Nango on, none of them off, so the rules never name
    /// Nango for a user off the flag.
    pub(crate) fn nango_apps(self, configured: &Arc<NangoApps>) -> Arc<NangoApps> {
        match self.nango {
            NangoFlag::On => Arc::clone(configured),
            NangoFlag::Off => Arc::new(NangoApps::default()),
        }
    }

    /// Composio's apps as the rules use them for this user: all of
    /// `configured` with Composio on, none of them off.
    pub(crate) fn composio_apps(self, configured: &Arc<ComposioApps>) -> Arc<ComposioApps> {
        match self.composio {
            ComposioFlag::On => Arc::clone(configured),
            ComposioFlag::Off => Arc::new(ComposioApps::default()),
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
    composio: &ComposioApps,
    connections: Vec<SourceConnection<Server>>,
) -> Resolution<Server> {
    // Keep each key's best connection from the source that counts for it.
    // A BTreeMap so the answer's order never depends on the input's.
    let mut counted: BTreeMap<ConnectorKey, (Status, SourceConnection<Server>)> = BTreeMap::new();
    for connection in connections {
        for key in identify_under(flag, &connection, overlays) {
            let counts = match &key {
                ConnectorKey::App(app) => {
                    Some(connection.source)
                        == counted_source(app, flag, overlays, connector, nango, composio)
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

        let provider = provider(&key, connection.source, overlays);
        resolved.push(Resolved {
            key,
            name: connection.name,
            status,
            surfaces,
            provider,
            mcp,
            needs_more_access: connection.grant == GrantState::NeedsScope,
        });
    }

    Resolution {
        mcp: McpConnections::new(user.clone(), resolved),
        api,
    }
}

/// The user's API access to `app` among `api` (a resolution's): the counted
/// connection's to `app` itself, else with the flag on the one to the
/// connector provider `app` is a product of, `provider` (rule 10). With the
/// flag off `provider` is never consulted, so the answer is as before the
/// connector existed.
pub(crate) fn api_access(
    api: Vec<ApiHandle>,
    app: &ConnectorId,
    flag: ConnectV2Flag,
    provider: Option<&ConnectorId>,
) -> Option<ApiHandle> {
    let mut product = None;
    for handle in api {
        if handle.app() == app {
            return Some(handle);
        }
        if flag == ConnectV2Flag::On && Some(handle.app()) == provider {
            product = Some(handle);
        }
    }
    product
}

/// The app a connect to `app` goes through (rule 10): `app` itself, or with
/// the flag on, when the connector serves no app `app`, the connector
/// provider it is a product of (`google` for `google_drive`). Connecting
/// again over that provider's working grant steps it up to the scopes the
/// product was refused.
pub(crate) fn connect_app(
    app: &ConnectorId,
    flag: ConnectV2Flag,
    connector_serves_app: bool,
    provider: Option<&ConnectorId>,
) -> ConnectorId {
    match (flag, connector_serves_app, provider) {
        (ConnectV2Flag::On, false, Some(provider)) => provider.clone(),
        _ => app.clone(),
    }
}

/// Who serves a counted connection through `source` to `key`. An app is
/// [`SourceKind::app_provider`]: an overlaid app's native row is Macro's
/// built-in directory, Macro's sign-in and grant. A server is the user's own,
/// [`Provider::Custom`], unless it is at an overlay's address: with the flag
/// on such a row is listed as a server (rule 5), but the user connected it
/// from Macro's built-in directory, not by typing its URL, so it is Macro's.
pub(crate) fn provider(key: &ConnectorKey, source: SourceKind, overlays: &Overlays) -> Provider {
    match key {
        ConnectorKey::App(_) => source.app_provider(),
        ConnectorKey::Server(url) if overlays.apps_at(url).next().is_some() => Provider::Macro,
        ConnectorKey::Server(_) => Provider::Custom,
    }
}

/// What a connection is to. A native row is an app only when its URL is
/// that app's overlay server (rule 5), and then it is every app overlaid at
/// that server, never also a server added by URL. A native row anywhere
/// else is a server added by URL. This is the flag-off reading; the rules
/// use [`identify_under`], which knows the flag.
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

/// What a connection is to under `flag`: as [`identify`] with the flag off.
/// With it on, the overlays name no app, so a native row at an overlay's
/// address is a server added by URL (rule 5): a direct connection the user
/// already made keeps listing and running instead of being hidden.
pub(crate) fn identify_under<Server>(
    flag: ConnectV2Flag,
    connection: &SourceConnection<Server>,
    overlays: &Overlays,
) -> Vec<ConnectorKey> {
    match flag {
        ConnectV2Flag::Off => identify(connection, overlays),
        ConnectV2Flag::On => vec![connection.key.clone()],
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
    composio: &ComposioApps,
) -> Option<SourceKind> {
    if *app == ConnectorId::github() {
        return Some(SourceKind::GithubLink);
    }

    match flag {
        ConnectV2Flag::Off if overlays.is_overlaid(app) => Some(SourceKind::Native),
        ConnectV2Flag::Off => Some(SourceKind::Pipedream),
        ConnectV2Flag::On => {
            let serving: Vec<SourceKind> = [
                (SourceKind::ConnectV2, connector.surfaces(app).is_some()),
                (SourceKind::Nango, nango.serves(app)),
                (SourceKind::Composio, composio.serves(app)),
            ]
            .into_iter()
            .filter_map(|(source, serves)| serves.then_some(source))
            .collect();
            preferred_source(&serving)
        }
    }
}

/// Whether `source` is read at all for a user under `rollout`: with
/// `connect-v2` off the connector's and Nango's connections are not, with it
/// on Pipedream's are not, and Nango's and Composio's are read only with
/// their own flag on too.
/// None is deleted, so turning a flag back gives them back.
pub(crate) fn reads(source: SourceKind, rollout: Rollout) -> bool {
    match (source, rollout.flag) {
        (SourceKind::ConnectV2, ConnectV2Flag::Off)
        | (SourceKind::Pipedream, ConnectV2Flag::On) => false,
        (SourceKind::Nango, _) => rollout.nango == NangoFlag::On,
        (SourceKind::Composio, _) => rollout.composio == ComposioFlag::On,
        (SourceKind::Native | SourceKind::GithubLink, _)
        | (SourceKind::Pipedream, ConnectV2Flag::Off)
        | (SourceKind::ConnectV2, ConnectV2Flag::On) => true,
    }
}

/// Whether a connection held by `source` can count for `sought`, whatever the
/// flag and the overlay table say: the table above, read by column.
pub(crate) fn can_count(source: SourceKind, sought: Sought<'_>) -> bool {
    match (source, sought) {
        (SourceKind::Native, _) => true,
        (SourceKind::GithubLink, Sought::App(app)) => *app == ConnectorId::github(),
        (
            SourceKind::Pipedream
            | SourceKind::ConnectV2
            | SourceKind::Nango
            | SourceKind::Composio,
            Sought::App(_),
        ) => true,
        (
            SourceKind::GithubLink
            | SourceKind::Pipedream
            | SourceKind::ConnectV2
            | SourceKind::Nango
            | SourceKind::Composio,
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

/// Whether `source` provides an API for `app` (rule 6): Pipedream, Nango and
/// Composio (their proxies) for every app, the connector where its catalog lists API
/// access, native servers and the GitHub link never.
fn source_provides_api(
    source: SourceKind,
    app: &ConnectorId,
    connector: &ConnectorSupport,
) -> bool {
    match source {
        SourceKind::Pipedream | SourceKind::Nango | SourceKind::Composio => true,
        SourceKind::ConnectV2 => connector
            .surfaces(app)
            .is_some_and(|surfaces| surfaces.api()),
        SourceKind::Native | SourceKind::GithubLink => false,
    }
}
