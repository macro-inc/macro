import {
  appsByIntegration,
  integrationId,
} from '@core/connectors/integration-id';
import type { AgentMcpServer } from '@service-storage/generated/schemas/agentMcpServer';
import type { AgentMcpServers } from '@service-storage/generated/schemas/agentMcpServers';
import type { ConnectionState } from './integration-ui';

/** A catalog entry reduced to what the agent stores. */
export function catalogEntryToMcpServer(entry: {
  slug: string;
  name: string;
}): AgentMcpServer {
  return { app_slug: integrationId(entry.slug), server_name: entry.name };
}

/** An agent's app access with its pins by integration id. */
export function integrationMcp(
  mcp: AgentMcpServers | undefined
): AgentMcpServers {
  if (!mcp) return { scope: 'owner_connections' };
  if (mcp.scope !== 'selected') return mcp;
  return { scope: 'selected', servers: appsByIntegration(mcp.servers) };
}

/** Appends `server` unless an entry with its slug is already listed. */
export function addMcpServer(
  list: readonly AgentMcpServer[],
  server: AgentMcpServer
): AgentMcpServer[] {
  const id = integrationId(server.app_slug);
  if (list.some((existing) => integrationId(existing.app_slug) === id)) {
    return [...list];
  }
  return [...list, server];
}

export function removeMcpServer(
  list: readonly AgentMcpServer[],
  appSlug: string
): AgentMcpServer[] {
  return list.filter((server) => server.app_slug !== appSlug);
}

/**
 * How a listed app reads for the viewer: connected if they hold a connection
 * for it, otherwise not. Selection is the agent's; connection is personal.
 */
export function mcpServerConnectionState(
  server: AgentMcpServer,
  connectedSlugs: ReadonlySet<string>
): ConnectionState {
  return connectedSlugs.has(integrationId(server.app_slug))
    ? 'connected'
    : 'disconnected';
}
