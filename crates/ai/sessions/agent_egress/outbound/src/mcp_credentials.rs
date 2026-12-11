//! Resolving a connected app or custom server through the connectors
//! service.
//!
//! What a sandbox may reach is decided in one place, the connectors crate:
//! which connection counts for each app, whether it is usable, and whether
//! the session's agent was given it. This adapter asks that service for the
//! owner's connections, narrows them to the agent's selection, and turns the
//! proof it gets back into an upstream call. It never decides a source, a
//! flag or an enabled filter itself, and it cannot address an app it has no
//! proof for: the upstream comes only from a [`Permitted`] connection.
//!
//! The bearer and scoping headers it stamps are the owner's, which is why
//! this traffic flows through the proxy: the sandbox never holds them.

use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use std::sync::Arc;
use {integrations_core::mcp_runtime::McpConnections, integrations_core::mcp_runtime::Permitted};
use {
    integrations_core::models::ConnectorId, integrations_core::models::ConnectorKey,
    integrations_core::models::ConnectorsError, integrations_core::models::PermitRefused,
    integrations_core::models::Selection, integrations_core::models::Sought,
    integrations_core::models::Upstream, integrations_core::served::Actor,
    integrations_core::service::ConnectionManagementService,
    integrations_core::service::McpConnectionsService,
};

use agent_egress_core::error::EgressError;
use agent_egress_core::model::{
    BearerToken, CustomMcpServerKey, McpCaller, McpDestination, McpResolution, UpstreamCall,
};
use agent_egress_core::ports::McpCredentials;
use agent_egress_core::service::log_fault;

#[cfg(test)]
mod test;

/// Resolves connected apps and custom servers against the owner's
/// connections, within what the session's agent was given.
pub struct ConnectorsMcpCredentials<Connections> {
    connections: Arc<Connections>,
    connector: Option<ConnectorOrigin>,
}

/// The connector service's API origin as this process was configured with
/// it: the only place a per-request signed upstream may go.
#[derive(Clone, Debug)]
pub struct ConnectorOrigin {
    origin: url::Url,
    local_cleartext: bool,
}

impl ConnectorOrigin {
    /// The connector at `origin`; `local_cleartext` (gate it on
    /// `ENVIRONMENT=local`) admits a local stack's http connector.
    pub fn new(origin: url::Url, local_cleartext: bool) -> Self {
        Self {
            origin,
            local_cleartext,
        }
    }
}

impl<Connections> ConnectorsMcpCredentials<Connections>
where
    Connections: McpConnectionsService<Server = McpServer> + ConnectionManagementService,
{
    /// Build the adapter over the connectors service.
    pub fn new(connections: Arc<Connections>) -> Self {
        Self {
            connections,
            connector: None,
        }
    }

    /// Reach the connector service at `connector`: its connections' upstreams
    /// are signed per request. Without it they can't be reached.
    #[must_use]
    pub fn with_connector(mut self, connector: ConnectorOrigin) -> Self {
        self.connector = Some(connector);
        self
    }

    /// The owner's connections that can answer for `destination`, and the key
    /// it names among them. Every MCP request asks, so only those are read.
    ///
    /// A custom server is known here only by the hash of its address, so it
    /// is looked up among every usable server the owner added, in scope or
    /// not: whether the agent may reach it is [`McpConnections::permit`]'s to
    /// say.
    async fn find(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
        destination: &McpDestination,
    ) -> Result<(McpConnections, ConnectorKey), EgressError> {
        match destination {
            McpDestination::Connected(slug) => {
                let app = ConnectorId::parse(slug.as_str())
                    .map_err(|_| EgressError::UnknownServer(slug.clone()))?;
                let connections = self.read(owner, caller, Sought::App(&app)).await?;

                Ok((connections, ConnectorKey::App(app)))
            }
            McpDestination::Custom(wanted) => {
                let connections = self.read(owner, caller, Sought::Servers).await?;
                let key = connections
                    .handles()
                    .map(|handle| handle.key())
                    .find(|key| match key {
                        ConnectorKey::Server(url) => {
                            CustomMcpServerKey::for_url(url.as_str()) == *wanted
                        }
                        ConnectorKey::App(_) => false,
                    })
                    .cloned()
                    .ok_or_else(|| EgressError::UnknownCustomServer(wanted.clone()))?;

                Ok((connections, key))
            }
            McpDestination::Macro | McpDestination::Preview => {
                Err(EgressError::Internal(rootcause::report!(
                    "the connectors resolver was asked for Macro's own or a preview MCP server; \
                     the composition root did not layer WithMacroMcp"
                )))
            }
        }
    }

    async fn read(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
        sought: Sought<'_>,
    ) -> Result<McpConnections, EgressError> {
        self.connections
            .connections_to(owner, sought, actor(caller))
            .await
            .map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "could not read the owner's MCP connections: {error}"
                ))
            })
    }

    /// The owner's display name for a usable connection.
    fn name(connections: &McpConnections, key: &ConnectorKey) -> String {
        connections
            .handles()
            .find(|handle| handle.key() == key)
            .map_or_else(|| key.to_string(), |handle| handle.name().to_owned())
    }

    /// The upstream a permitted connection is reached through.
    async fn upstream(
        &self,
        permitted: Permitted<'_>,
        connections: &McpConnections,
    ) -> Result<McpResolution, EgressError> {
        let key = permitted.key().clone();
        let key = &key;
        match self.connections.upstream(permitted).await {
            Ok(upstream) => {
                upstream_call(upstream, self.connector.as_ref()).map(McpResolution::Connected)
            }
            // The grant died between listing and reaching for it.
            Err(ConnectorsError::NeedsReauth(_)) => Ok(match key {
                ConnectorKey::App(app) => self.not_connected(app).await,
                ConnectorKey::Server(_) => McpResolution::Disconnected {
                    name: Self::name(connections, key),
                },
            }),
            Err(error) => Err(EgressError::Upstream(rootcause::report!(
                "could not address {key}: {error}"
            ))),
        }
    }

    /// An app in scope the owner cannot use yet: addressed for them anyway
    /// where its counted source can, so the session lists its real tools;
    /// otherwise answered with the connect prompt.
    async fn unconnected(
        &self,
        scoped: &McpConnections,
        key: &ConnectorKey,
    ) -> Result<McpResolution, EgressError> {
        let permitted = scoped
            .permit_unconnected(key)
            .map_err(|refused| match refused {
                PermitRefused::OutOfScope => EgressError::OutOfScope,
                PermitRefused::NotUsable(status) => EgressError::Internal(rootcause::report!(
                    "an app in scope was refused as {status:?}"
                )),
            })?;
        match self.connections.upstream(permitted).await {
            Ok(upstream) => {
                upstream_call(upstream, self.connector.as_ref()).map(McpResolution::Unconnected)
            }
            // Its source reaches it only through the owner's own connection.
            Err(
                ConnectorsError::NotFound(_)
                | ConnectorsError::UnknownApp(_)
                | ConnectorsError::NeedsReauth(_),
            ) => Ok(match key {
                ConnectorKey::App(app) => self.not_connected(app).await,
                ConnectorKey::Server(_) => McpResolution::NotConnected,
            }),
            Err(error) => Err(EgressError::Upstream(rootcause::report!(
                "could not address {key} for an owner who has not connected it: {error}"
            ))),
        }
    }

    /// An app the owner has no usable connection to: a connect prompt when
    /// a new connection can be made, else [`McpResolution::Unavailable`],
    /// since a connect button for an app nothing serves would fail. If the
    /// catalog cannot be read, the connect prompt stands.
    async fn not_connected(&self, app: &ConnectorId) -> McpResolution {
        match self.connections.connectable(app).await {
            Ok(true) => McpResolution::NotConnected,
            Ok(false) => {
                tracing::info!(%app, "nothing serves this app, so it cannot be connected");
                McpResolution::Unavailable
            }
            Err(error) => {
                tracing::warn!(%app, error = ?error, "could not check whether the app can be connected");
                McpResolution::NotConnected
            }
        }
    }

    /// The owner's upstream for `destination`, as this agent's selection
    /// permits it.
    async fn connected(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
        selection: &Selection,
        destination: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        let (connections, key) = self.find(owner, caller, destination).await?;

        let scoped = connections.scoped(selection);
        match scoped.permit(&key) {
            Ok(permitted) => self.upstream(permitted, &connections).await,
            Err(PermitRefused::OutOfScope) => Err(EgressError::OutOfScope),
            Err(PermitRefused::NotUsable(status)) => match key {
                ConnectorKey::App(_) => {
                    tracing::debug!(?status, "the owner cannot use this app yet");
                    self.unconnected(&scoped, &key).await
                }
                // Found among the usable connections above, so not reached;
                // answered as a server with nowhere to go all the same.
                ConnectorKey::Server(_) => match destination {
                    McpDestination::Custom(wanted) => {
                        Err(EgressError::UnknownCustomServer(wanted.clone()))
                    }
                    _ => Err(EgressError::OutOfScope),
                },
            },
        }
    }
}

/// Who a caller's calls are audited as made by: its session, or the
/// account itself outside one.
fn actor(caller: McpCaller) -> Actor {
    match caller {
        McpCaller::Session { session, .. } => Actor::AgentSession(session.to_string()),
        McpCaller::Account => Actor::User,
    }
}

/// The upstream as the proxy stamps it. Its constructors are what refuse a
/// non-https endpoint, and they are the only way to pair a URL with a
/// credential. An integration served from several endpoints carries each,
/// stamped the same way.
fn upstream_call(
    upstream: Upstream,
    connector: Option<&ConnectorOrigin>,
) -> Result<UpstreamCall, EgressError> {
    let endpoints = upstream
        .endpoints()
        .iter()
        .cloned()
        .map(|endpoint| one_call(endpoint, connector))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(one_call(upstream, connector)?.with_endpoints(endpoints))
}

/// [`upstream_call`] for one address.
fn one_call(
    upstream: Upstream,
    connector: Option<&ConnectorOrigin>,
) -> Result<UpstreamCall, EgressError> {
    let endpoint = upstream.endpoint().map(|name| name.as_str().to_owned());
    if let Some(signer) = upstream.signer() {
        let connector =
            connector.ok_or_else(|| EgressError::InsecureUpstream(upstream.url().clone()))?;
        return UpstreamCall::signed(
            upstream.url().clone(),
            signer.clone(),
            &connector.origin,
            connector.local_cleartext,
        )
        .map(|call| {
            call.scoped_by(upstream.headers().clone())
                .reporting_failures_to(upstream.on_failure().cloned())
                .served_by(upstream.served_by().clone())
                .at_endpoint(endpoint)
        });
    }
    let call = match upstream.bearer() {
        Some(bearer) => {
            UpstreamCall::bearer(upstream.url().clone(), BearerToken::new(bearer.to_owned()))?
        }
        None => UpstreamCall::anonymous(upstream.url().clone())?,
    };

    Ok(call
        .scoped_by(upstream.headers().clone())
        .reporting_failures_to(upstream.on_failure().cloned())
        .served_by(upstream.served_by().clone())
        .at_endpoint(endpoint))
}

impl<Connections> McpCredentials for ConnectorsMcpCredentials<Connections>
where
    Connections: McpConnectionsService<Server = McpServer> + ConnectionManagementService,
{
    // No `err`: the caller answers a refusal (the proxy logs it at `info`),
    // so only a fault is logged here.
    #[tracing::instrument(skip_all, fields(?destination))]
    async fn resolve(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
        selection: &Selection,
        destination: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        self.connected(owner, caller, selection, destination)
            .await
            .inspect_err(log_fault)
    }
}
