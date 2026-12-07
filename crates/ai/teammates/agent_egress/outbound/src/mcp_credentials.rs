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
use {
    connectors_core::models::ConnectorId, connectors_core::models::ConnectorKey,
    connectors_core::models::ConnectorsError, connectors_core::models::PermitRefused,
    connectors_core::models::Selection, connectors_core::models::Sought,
    connectors_core::models::Upstream, connectors_core::service::McpConnectionsService,
    connectors_core::tokens::CallContext,
};
use {
    connectors_outbound::composition::McpConnections, connectors_outbound::composition::Permitted,
};

use agent_egress_core::error::EgressError;
use agent_egress_core::model::{
    BearerToken, CustomMcpServerKey, McpCaller, McpDestination, McpResolution, TrustedService,
    UpstreamCall,
};
use agent_egress_core::ports::McpCredentials;
use agent_egress_core::service::log_fault;

#[cfg(test)]
mod test;

/// Resolves connected apps and custom servers against the owner's
/// connections, within what the session's agent was given.
pub struct ConnectorsMcpCredentials<Connections> {
    connections: Arc<Connections>,
    connector_service: Option<TrustedService>,
}

impl<Connections> ConnectorsMcpCredentials<Connections>
where
    Connections: McpConnectionsService<Server = McpServer>,
{
    /// Build the adapter over the connectors service.
    pub fn new(connections: Arc<Connections>) -> Self {
        Self {
            connections,
            connector_service: None,
        }
    }

    /// Reach Macro's own connector service, at `service`, on its private
    /// address: an upstream the connectors mark as the service
    /// ([`Upstream::is_macro_service`]) and whose URL is exactly `service`'s
    /// origin. Without it, such an upstream is held to every other's rules.
    #[must_use]
    pub fn with_connector_service(mut self, service: TrustedService) -> Self {
        self.connector_service = Some(service);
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
        destination: &McpDestination,
    ) -> Result<(McpConnections, ConnectorKey), EgressError> {
        match destination {
            McpDestination::Connected(slug) => {
                let app = ConnectorId::parse(slug.as_str())
                    .map_err(|_| EgressError::UnknownServer(slug.clone()))?;
                let connections = self.read(owner, Sought::App(&app)).await?;

                Ok((connections, ConnectorKey::App(app)))
            }
            McpDestination::Custom(wanted) => {
                let connections = self.read(owner, Sought::Servers).await?;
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
        sought: Sought<'_>,
    ) -> Result<McpConnections, EgressError> {
        self.connections
            .connections_to(owner, sought)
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
        caller: McpCaller,
        permitted: Permitted<'_>,
        connections: &McpConnections,
    ) -> Result<McpResolution, EgressError> {
        let key = permitted.key().clone();
        let key = &key;
        match self
            .connections
            .upstream(permitted, &call_context(caller))
            .await
        {
            Ok(upstream) => upstream_call(upstream, self.connector_service.as_ref())
                .map(McpResolution::Connected),
            // The grant died between listing and reaching for it.
            Err(ConnectorsError::NeedsReauth(_)) => Ok(match key {
                ConnectorKey::App(_) => McpResolution::NotConnected,
                ConnectorKey::Server(_) => McpResolution::Disconnected {
                    name: Self::name(connections, key),
                },
            }),
            Err(error) => Err(EgressError::Upstream(rootcause::report!(
                "could not address {key}: {error}"
            ))),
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
        let (connections, key) = self.find(owner, destination).await?;

        let scoped = connections.scoped(selection);
        match scoped.permit(&key) {
            Ok(permitted) => self.upstream(caller, permitted, &connections).await,
            Err(PermitRefused::OutOfScope) => Err(EgressError::OutOfScope),
            Err(PermitRefused::NotUsable(status)) => match key {
                // No source reaches an app without the owner's own
                // connection: the proxy answers with how to connect it.
                ConnectorKey::App(_) => {
                    tracing::debug!(?status, "the owner cannot use this app yet");
                    Ok(McpResolution::NotConnected)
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

/// Who a call is made for, as the connectors hear it: a session's agent and
/// session, so a source minting per call (the connector service) names them
/// in its credential and two agents of one owner never share one. The
/// session's bound agent, never one the sandbox names.
fn call_context(caller: McpCaller) -> CallContext {
    match caller {
        McpCaller::Session { agent, session } => CallContext {
            agent_id: Some(agent.as_uuid()),
            agent_session_id: Some(session.as_uuid()),
            routine_id: None,
        },
        McpCaller::Account => CallContext::default(),
    }
}

/// The upstream as the proxy stamps it. Its constructors are what refuse a
/// non-https endpoint, and they are the only way to pair a URL with a
/// credential. Macro's own connector service, when configured, is reached
/// on its private address, but only at exactly its origin.
fn upstream_call(
    upstream: Upstream,
    connector_service: Option<&TrustedService>,
) -> Result<UpstreamCall, EgressError> {
    let call = match (upstream.bearer(), connector_service) {
        (Some(bearer), Some(service)) if upstream.is_macro_service() => {
            UpstreamCall::trusted_service(
                upstream.url().clone(),
                BearerToken::new(bearer.to_owned()),
                service,
            )?
        }
        (Some(bearer), _) => {
            UpstreamCall::bearer(upstream.url().clone(), BearerToken::new(bearer.to_owned()))?
        }
        (None, _) => UpstreamCall::anonymous(upstream.url().clone())?,
    };

    Ok(call.scoped_by(upstream.headers().clone()))
}

impl<Connections> McpCredentials for ConnectorsMcpCredentials<Connections>
where
    Connections: McpConnectionsService<Server = McpServer>,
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
