/**
 * The mcp area's names, routes and limits, in one place. Nothing else in
 * the area holds one.
 */

/** The owner of the area's state directories. */
export const owner = 'mcp';

/** Where each call is counted, in the run bucket: one JSON Lines file per owner's day. */
export const ledgerDirectory = 'calls';

/** The variable the running agent sets in a script's process: the wake it runs in. */
export const wakeVariable = 'MUPPET_WAKE_ID';

/** What calls made outside any running wake count under, together, for the per-wake cap. */
export const outsideWake = 'outside-a-wake';

/** The agent harness's routes for the teammate's own connections, under the relay's `agent-harness` service. */
export const routes = {
  apps: 'teammates/me/connected-apps',
  search: 'teammates/me/connected-apps/tools',
  tools: (kind: string, key: string) =>
    `teammates/me/connected-apps/${encodeURIComponent(kind)}/${encodeURIComponent(key)}/tools`,
  calls: (kind: string, key: string) =>
    `teammates/me/connected-apps/${encodeURIComponent(kind)}/${encodeURIComponent(key)}/calls`,
  /** The image's stdio servers, and which the owner turned on. */
  stdioServers: 'teammates/me/stdio-servers',
} as const;

/** The relay's own routes to the stdio servers the agent's process hosts (`context/relay.ts`). */
export const stdioRoutes = {
  /** The servers in the image's catalog that the owner turned on. */
  list: 'local/mcp-stdio',
  tools: (name: string) => `local/mcp-stdio/${encodeURIComponent(name)}/tools`,
  calls: (name: string) => `local/mcp-stdio/${encodeURIComponent(name)}/calls`,
} as const;

/** The name the stdio host serves under among the relay's local routes (`/local/<name>/...`). */
export const stdioLocalRoute = 'mcp-stdio';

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
