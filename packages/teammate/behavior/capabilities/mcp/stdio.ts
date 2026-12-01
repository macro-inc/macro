/**
 * The local stdio MCP servers the image allows (`MUPPET_MCP_STDIO_CATALOG_JSON`)
 * and the owner turned on, hosted by the agent's own process and reached by
 * scripts through the relay's local route `/local/mcp-stdio/<name>/…`. A server is
 * started on first use in a wake the agent is running, under the sandbox
 * scripts and Claude Code run under, and stopped when the wake ends; one
 * that crashes is started again once in that wake, then refused. A request
 * that names no running wake (none, a made-up id, or one that ended) gets a
 * server for itself alone. Whether a name may be used is read
 * from the harness on every request, so the owner turning one off applies at
 * once.
 */
import { z } from 'zod';
import type { Trace } from '../../agent/claude.ts';
import type { StdioEntry } from '../../context/startup.ts';
import { ConnectedTool, notEnabledCode, wakeHeader } from './harness.ts';

/** The harness's list of the image's stdio servers, with the owner's choice for each. */
const HarnessStdioServers = z.array(
  z.object({ name: z.string(), description: z.string(), enabled: z.boolean() })
);

/** One running server, as the host uses it. */
export type StdioSession = {
  readonly listTools: (signal: AbortSignal) => Promise<unknown[]>;
  readonly callTool: (
    tool: string,
    input: Readonly<Record<string, unknown>>,
    signal: AbortSignal
  ) => Promise<unknown>;
  readonly close: () => Promise<void>;
  /** False once the process has exited or its transport closed. */
  readonly alive: () => boolean;
};

/** What the owner turned on: the names, or that the harness couldn't say. */
export type Enabled =
  | { readonly kind: 'ok'; readonly names: ReadonlySet<string> }
  | { readonly kind: 'failed' };

export type StdioHostPorts = {
  readonly catalog: Readonly<Record<string, StdioEntry>>;
  readonly enabled: () => Promise<Enabled>;
  readonly start: (name: string, entry: StdioEntry) => Promise<StdioSession>;
  readonly trace: Trace;
};

/** How many times one wake may start one server: the first start and one restart. */
const startsPerWake = 2;

/** A tool's result as an MCP server gives it; `isError` may be left out. */
const ToolResult = z.object({
  isError: z.boolean().optional(),
  content: z.array(z.record(z.string(), z.unknown())),
  structuredContent: z.record(z.string(), z.unknown()).optional(),
});

const CallBody = z.object({
  tool: z.string().min(1),
  arguments: z.record(z.string(), z.unknown()).optional(),
});

const json = (status: number, body: unknown): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });

const code = (status: number, value: string): Response =>
  json(status, { code: value });

type Slot = {
  session: Promise<StdioSession> | undefined;
  starts: number;
};

export const stdioHost = ({
  catalog,
  enabled,
  start,
  trace,
}: StdioHostPorts) => {
  // `${wake}\n${name}`: a newline is in neither.
  const slots = new Map<string, Slot>();
  // The wakes running now: only these keep a server between requests.
  const live = new Set<string>();
  const keyOf = (wake: string, name: string) => `${wake}\n${name}`;

  const started = (name: string, entry: StdioEntry) =>
    trace('agent.mcp.stdio.start', async (span) => {
      span.set('mcp.server.kind', 'stdio');
      span.set('mcp.server.key', name);
      try {
        const session = await start(name, entry);
        span.set('mcp.outcome', 'ok');
        return session;
      } catch (error) {
        span.set('mcp.outcome', 'upstream_failed');
        span.fail?.('start_failed');
        throw error;
      }
    });

  /** This wake's session of `name`: the running one, a restart, or undefined once it may not start again. */
  const sessionOf = async (
    wake: string,
    name: string,
    entry: StdioEntry
  ): Promise<StdioSession | undefined> => {
    const key = keyOf(wake, name);
    const slot = slots.get(key) ?? { session: undefined, starts: 0 };
    slots.set(key, slot);
    const current = slot.session;
    const running = await current?.catch(() => undefined);
    if (running?.alive()) return running;
    // Another request of the wake started it again while this one waited.
    if (slot.session !== current) return sessionOf(wake, name, entry);
    if (slot.starts >= startsPerWake) return undefined;
    slot.starts += 1;
    slot.session = started(name, entry);
    return slot.session.catch(() => undefined);
  };

  /** Runs `use` on a session: this wake's, or, outside a wake, one started for this request alone. */
  const withSession = async (
    wake: string | undefined,
    name: string,
    entry: StdioEntry,
    use: (session: StdioSession) => Promise<Response>
  ): Promise<Response> => {
    if (wake === undefined) {
      const session = await started(name, entry).catch(() => undefined);
      if (session === undefined) return code(502, 'start_failed');
      try {
        return await use(session);
      } finally {
        await session.close().catch(() => undefined);
      }
    }
    const session = await sessionOf(wake, name, entry);
    if (session === undefined) return code(502, 'start_failed');
    return use(session);
  };

  /** What a session's failure means: the request given up, or the server gone. */
  const failed = (session: StdioSession, signal: AbortSignal): Response =>
    signal.aborted
      ? code(504, 'timed_out')
      : session.alive()
        ? code(502, 'server_error')
        : code(502, 'crashed');

  return {
    /** Answers a relayed request for `/local/mcp-stdio/<name>/<rest>` (`name` empty for the list). */
    handle: async (
      request: Request,
      name: string,
      rest: string
    ): Promise<Response> => {
      // The list: what is in the image's catalog and turned on.
      if (name === '' && rest === '' && request.method === 'GET') {
        const on = await enabled();
        if (on.kind === 'failed') return code(503, 'enabled_unknown');
        return json(
          200,
          Object.entries(catalog)
            .filter(([each]) => on.names.has(each))
            .map(([each, { description }]) => ({ name: each, description }))
        );
      }
      const entry = Object.hasOwn(catalog, name) ? catalog[name] : undefined;
      if (entry === undefined) return code(404, 'not_found');
      const on = await enabled();
      if (on.kind === 'failed') return code(503, 'enabled_unknown');
      if (!on.names.has(name)) return code(403, notEnabledCode);
      const given = request.headers.get(wakeHeader) || undefined;
      const wake = given !== undefined && live.has(given) ? given : undefined;
      const { signal } = request;
      if (rest === 'tools' && request.method === 'GET')
        return withSession(wake, name, entry, async (session) => {
          try {
            const listed = z
              .array(ConnectedTool)
              .safeParse(await session.listTools(signal));
            return listed.success
              ? json(200, listed.data)
              : code(502, 'unexpected');
          } catch {
            return failed(session, signal);
          }
        });
      if (rest === 'calls' && request.method === 'POST') {
        const body = CallBody.safeParse(
          await request.json().catch(() => undefined)
        );
        if (!body.success) return code(400, 'bad_request');
        return withSession(wake, name, entry, async (session) => {
          try {
            const result = ToolResult.safeParse(
              await session.callTool(
                body.data.tool,
                body.data.arguments ?? {},
                signal
              )
            );
            return result.success
              ? json(200, {
                  isError: result.data.isError ?? false,
                  content: result.data.content,
                  structuredContent: result.data.structuredContent ?? null,
                })
              : code(502, 'unexpected');
          } catch {
            return failed(session, signal);
          }
        });
      }
      return code(404, 'not_found');
    },
    /** A wake began: its requests keep their servers until it ends. */
    startWake: (wake: string): void => {
      live.add(wake);
    },
    /** Stops every server the wake started; its id keeps none again. */
    endWake: async (wake: string): Promise<void> => {
      live.delete(wake);
      const ending = [...slots.entries()].filter(([key]) =>
        key.startsWith(`${wake}\n`)
      );
      for (const [key] of ending) slots.delete(key);
      await Promise.all(
        ending.map(async ([, slot]) => {
          const session = await slot.session?.catch(() => undefined);
          await session?.close().catch(() => undefined);
        })
      );
    },
  };
};

export type StdioHost = ReturnType<typeof stdioHost>;

/** The harness's list of the teammate's stdio servers: what the owner turned on, by name. */
export const enabledNames = (body: unknown): Enabled => {
  const parsed = HarnessStdioServers.safeParse(body);
  return parsed.success
    ? {
        kind: 'ok',
        names: new Set(
          parsed.data.filter(({ enabled }) => enabled).map(({ name }) => name)
        ),
      }
    : { kind: 'failed' };
};

/** What the runtime reports at boot: the image's catalog, names and descriptions only. */
export const catalogReport = (
  catalog: Readonly<Record<string, StdioEntry>>
): { readonly catalog: readonly { name: string; description: string }[] } => ({
  catalog: Object.entries(catalog).map(([name, { description }]) => ({
    name,
    description,
  })),
});
