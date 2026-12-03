/**
 * The mcp area's shared names, routes and limits. A constant only one file
 * uses stays beside its use.
 */
import { localPrefix } from '../../context/relay.ts';
import type { ServerKind } from './guarded.ts';

/** The owner of the area's state directories. */
export const owner = 'mcp';

/** Where each call is counted, in the run bucket: one JSON Lines file per owner's day. */
export const ledgerDirectory = 'calls';

/** The variable the running agent sets in a script's process: the wake it runs in. */
export { wakeVariable } from '../secrets/config.ts';

/** What calls made outside any running wake count under, together, for the per-wake cap. */
export const outsideWake = 'outside-a-wake';

/** The agent harness's routes for the teammate's own connections, under the relay's `agent-harness` service. */
export const routes = {
  apps: 'teammates/me/connected-apps',
  search: 'teammates/me/connected-apps/tools',
  tools: (kind: ServerKind, key: string) =>
    `teammates/me/connected-apps/${encodeURIComponent(kind)}/${encodeURIComponent(key)}/tools`,
  calls: (kind: ServerKind, key: string) =>
    `teammates/me/connected-apps/${encodeURIComponent(kind)}/${encodeURIComponent(key)}/calls`,
} as const;

/** How many calls a wake, and an owner's day, may make. */
export type McpCaps = {
  readonly perWake: number;
  readonly perDay: number;
};

/** The caps when `agent.json` doesn't set them. */
export const defaultMcpCaps: McpCaps = { perWake: 200, perDay: 2000 };

/** The caps `agent.json` sets, or the defaults. */
export const mcpCapsOf = (settings: {
  readonly mcpCallsPerWake?: number | undefined;
  readonly mcpCallsPerDay?: number | undefined;
}): McpCaps => ({
  perWake: settings.mcpCallsPerWake ?? defaultMcpCaps.perWake,
  perDay: settings.mcpCallsPerDay ?? defaultMcpCaps.perDay,
});

export type McpLimits = {
  /** How long one call may take, its answer included, before it is given up. */
  readonly callTimeoutMs: number;
  /** The most of a call's result (its content and structured content, as JSON) handed back. */
  readonly resultBytes: number;
  /** How long a listing or a search may take. */
  readonly listTimeoutMs: number;
  /** The most of an answer read off the wire; a longer one is given up, not cut. */
  readonly answerBytes: number;
};

export const limits: McpLimits = {
  callTimeoutMs: 60_000,
  resultBytes: 256 * 1024,
  // The harness gives each app 5 seconds in a search; this leaves room for the hop.
  listTimeoutMs: 30_000,
  answerBytes: 4 * 1024 * 1024,
};

/** How long to wait after a 429 that names no Retry-After. */
export const defaultRetryAfterMs = 1_000;

/** The name the own-server host serves under among the relay's local routes (`/local/<name>/...`). */
export const ownLocalRoute = 'mcp-own';

/** The relay's own routes to the agent's own remote MCP servers (`config/mcp.json`), hosted by its process. */
export const ownRoutes = {
  list: `${localPrefix}/${ownLocalRoute}`,
  tools: (name: string) =>
    `${localPrefix}/${ownLocalRoute}/${encodeURIComponent(name)}/tools`,
  calls: (name: string) =>
    `${localPrefix}/${ownLocalRoute}/${encodeURIComponent(name)}/calls`,
} as const;

/** The agent's own servers, in its repository: `config/mcp.json`. */
export const ownConfigDirectory = 'config';
export const ownConfigFile = 'mcp.json';
