/**
 * The sessions of the agent's own remote MCP servers (`own.ts`), in its own
 * process, behind the relay's local route. A server is started on first use
 * in a wake the agent is running and closed when the wake ends; one that
 * drops is started again once in that wake, then refused. A request that
 * names no running wake is refused, so a key is disclosed only for a wake,
 * at most twice for each address and auth it serves (each disclosure is in
 * the vault's audit). The catalog is read on every request, so a
 * server added mid-wake is served at once, and one whose address or auth
 * changed gets a fresh session (and a fresh start budget). Every failure
 * says why, to the agent and on the span.
 */
import { z } from 'zod';
import type { Trace } from '../../agent/claude.ts';
import { refused } from './gate.ts';
import type { ServerKind } from './guarded.ts';
import { ConnectedTool, wakeHeader } from './harness.ts';

/** One running server, as the host uses it. */
export type Session = {
  readonly listTools: (signal: AbortSignal) => Promise<unknown[]>;
  readonly callTool: (
    tool: string,
    input: Readonly<Record<string, unknown>>,
    signal: AbortSignal
  ) => Promise<unknown>;
  readonly close: () => Promise<void>;
  /** False once its connection has closed. */
  readonly alive: () => boolean;
};

/**
 * What the host is given: the kind its spans carry, the catalog (read on
 * every request), and how to start one session for a wake (`undefined`
 * outside one).
 */
export type HostPorts<Entry extends { readonly description: string }> = {
  readonly kind: ServerKind;
  readonly catalog: () => Promise<Readonly<Record<string, Entry>>>;
  readonly start: (
    name: string,
    entry: Entry,
    wake: string
  ) => Promise<Session>;
  /** What of an entry its session depends on: a change to it starts a new one. */
  readonly identity: (entry: Entry) => unknown;
  readonly trace: Trace;
};

/** How many times one wake may start one server entry: the first start and one restart. */
export const startsPerWake = 2;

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

/** A thrown value's message, for the agent: what the start or catalog said went wrong. */
const messageOf = (error: unknown): string =>
  error instanceof Error && error.message !== ''
    ? error.message
    : 'it failed without saying why';

/** A thrown value's kind, for the span: never its text. */
const kindOf = (error: unknown): string =>
  error instanceof Error ? error.name : typeof error;

type Started =
  | { readonly kind: 'ok'; readonly session: Session }
  | { readonly kind: 'failed'; readonly reason: string };

const ended: Started = { kind: 'failed', reason: 'the wake ended' };

type Slot = {
  /** The entry this slot's session was started for, as JSON. */
  readonly entry: string;
  session: Promise<Started> | undefined;
  starts: number;
};

export const serverHost = <Entry extends { readonly description: string }>({
  kind,
  catalog,
  start,
  identity,
  trace,
}: HostPorts<Entry>) => {
  // `${wake}\n${name}`: a newline is in neither.
  const slots = new Map<string, Slot>();
  // The wakes running now: only these keep a server between requests.
  const live = new Set<string>();
  const keyOf = (wake: string, name: string) => `${wake}\n${name}`;

  const started = (
    name: string,
    entry: Entry,
    wake: string
  ): Promise<Started> =>
    trace(`agent.mcp.${kind}.start`, async (span) => {
      span.set('mcp.server.kind', kind);
      span.set('mcp.server.key', name);
      try {
        const session = await start(name, entry, wake);
        span.set('mcp.outcome', 'ok');
        return { kind: 'ok', session };
      } catch (error) {
        span.set('mcp.outcome', 'start_failed');
        span.set('mcp.start.error', kindOf(error));
        span.fail?.('start_failed');
        return { kind: 'failed', reason: messageOf(error) };
      }
    });

  const closed = async (session: Promise<Started> | undefined) => {
    const was = await session;
    if (was?.kind === 'ok') await was.session.close().catch(() => undefined);
  };

  /** This wake's session of `name` for this entry: the running one, a restart, or why there is none. */
  const sessionOf = async (
    wake: string,
    name: string,
    entry: Entry
  ): Promise<Started> => {
    const key = keyOf(wake, name);
    const fingerprint = JSON.stringify(identity(entry));
    const old = slots.get(key);
    // A changed entry (a new address or key) is a new server: the old session goes.
    if (old !== undefined && old.entry !== fingerprint) {
      slots.delete(key);
      await closed(old.session);
    }
    // The wake may have ended while this request waited: it keeps nothing.
    if (!live.has(wake)) return ended;
    const slot = slots.get(key) ?? {
      entry: fingerprint,
      session: undefined,
      starts: 0,
    };
    slots.set(key, slot);
    const current = slot.session;
    const running = await current;
    if (!live.has(wake)) return ended;
    if (running?.kind === 'ok' && running.session.alive()) return running;
    // Another request of the wake started it again while this one waited.
    if (slot.session !== current) return sessionOf(wake, name, entry);
    if (slot.starts >= startsPerWake)
      return {
        kind: 'failed',
        reason:
          running?.kind === 'failed'
            ? `it was started ${startsPerWake} times this wake and failed: ${running.reason}`
            : `it dropped ${startsPerWake} times this wake`,
      };
    slot.starts += 1;
    slot.session = started(name, entry, wake);
    const fresh = await slot.session;
    // Ended while it started: it is never used (endWake closes it too).
    if (!live.has(wake)) {
      await closed(slot.session);
      slots.delete(key);
      return ended;
    }
    return fresh;
  };

  /** Runs `use` on this wake's session of the server; outside a running wake, refused. */
  const withSession = async (
    wake: string | undefined,
    name: string,
    entry: Entry,
    use: (session: Session) => Promise<Response>
  ): Promise<Response> => {
    if (wake === undefined)
      return refused(
        409,
        'your own MCP servers are used in a wake: call it from a script in one'
      );
    const session = await sessionOf(wake, name, entry);
    if (session.kind === 'failed')
      return refused(502, `"${name}" didn't start: ${session.reason}`);
    return use(session.session);
  };

  /** What a session's failure means: the request given up, or the server gone. */
  const failed = (
    session: Session,
    signal: AbortSignal,
    error: unknown
  ): Response =>
    signal.aborted
      ? refused(504, 'the server took too long to answer')
      : session.alive()
        ? refused(502, `the server answered with an error: ${messageOf(error)}`)
        : refused(502, 'the server closed the connection');

  return {
    /** Answers a relayed request for `/local/<route>/<name>/<rest>` (`name` empty for the list). */
    handle: async (
      request: Request,
      name: string,
      rest: string
    ): Promise<Response> => {
      let entries: Readonly<Record<string, Entry>>;
      try {
        entries = await catalog();
      } catch (error) {
        return refused(503, messageOf(error));
      }
      if (name === '' && rest === '' && request.method === 'GET')
        return json(
          200,
          Object.entries(entries).map(([each, { description }]) => ({
            name: each,
            description,
          }))
        );
      const entry = Object.hasOwn(entries, name) ? entries[name] : undefined;
      if (entry === undefined) return refused(404, `no server "${name}"`);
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
              : refused(502, "the server's tool list isn't MCP's shape");
          } catch (error) {
            return failed(session, signal, error);
          }
        });
      if (rest === 'calls' && request.method === 'POST') {
        const body = CallBody.safeParse(
          await request.json().catch(() => undefined)
        );
        if (!body.success) return refused(400, 'a call is { tool, arguments }');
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
              : refused(502, "the server's answer isn't MCP's shape");
          } catch (error) {
            return failed(session, signal, error);
          }
        });
      }
      return refused(404, `no route ${rest} for "${name}"`);
    },
    /** A wake began: its requests keep their servers until it ends. */
    startWake: (wake: string): void => {
      live.add(wake);
    },
    /** Closes every server the wake started; its id keeps none again. */
    endWake: async (wake: string): Promise<void> => {
      live.delete(wake);
      const ending = [...slots.entries()].filter(([key]) =>
        key.startsWith(`${wake}\n`)
      );
      for (const [key] of ending) slots.delete(key);
      await Promise.all(ending.map(([, slot]) => closed(slot.session)));
    },
  };
};

export type ServerHost = ReturnType<typeof serverHost>;
