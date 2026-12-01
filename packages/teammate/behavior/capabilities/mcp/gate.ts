/**
 * The relay's gate on connected-app calls, in the agent's own process. The
 * mcp capability checks the guards and caps in a script's process too, but
 * a script can call the relay without it: here is where they hold. A call
 * (`POST agent-harness/teammates/me/connected-apps/<kind>/<key>/calls`)
 * passes the guards, with the server's name from the harness, and the caps,
 * on the agent's ledger; anything else under `connected-apps` but a GET is
 * refused. A hosted stdio server's call (`POST local/mcp-stdio/<name>/calls`) is
 * checked the same way, and only the agent's own process may report the
 * image's stdio catalog. Everything else goes by.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Trace } from '../../agent/claude.ts';
import { relayRefusalHeader } from '../../context/relay.ts';
import { stdioLocalRoute } from './config.ts';
import { admit, badKey, type Check, isServerKind } from './guarded.ts';
import { wakeHeader } from './harness.ts';

export type GatePorts = Omit<Check, 'now'> & {
  readonly clock: Pick<Clock, 'now'>;
  /**
   * The key a request's calls count under for the per-wake cap: its wake
   * if that wake is running, else one shared key for every other caller,
   * so a made-up wake id earns no calls of its own.
   */
  readonly wakeKey: (given: string | undefined) => string;
  /**
   * The connected server's name, as the harness lists it; undefined when
   * the harness doesn't list it (not the teammate's), and a throw when it
   * can't say.
   */
  readonly serverName: (
    kind: string,
    key: string
  ) => Promise<string | undefined>;
  readonly trace: Trace;
};

const CallBody = z.object({
  tool: z.string().min(1),
  arguments: z.record(z.string(), z.unknown()).optional(),
});

/** The relay's own refusal, with a reason the capability passes on. */
export const refused = (status: number, reason: string): Response =>
  new Response(JSON.stringify({ reason }), {
    status,
    headers: { 'content-type': 'application/json', [relayRefusalHeader]: '1' },
  });

const decoded = (segment: string): string | undefined => {
  try {
    return decodeURIComponent(segment);
  } catch {
    return undefined;
  }
};

/** Whether `path` (segments, any case) starts with `prefix`. */
const under = (path: readonly string[], prefix: readonly string[]): boolean =>
  prefix.every((segment, index) => path[index]?.toLowerCase() === segment);

const appsPrefix = ['agent-harness', 'teammates', 'me', 'connected-apps'];
const stdioPrefix = ['local', stdioLocalRoute];

/**
 * Checks one call to a server, wherever it is going: the guards, then the
 * caps, counted here. An answer to give instead, or undefined to let it go.
 */
export const gateCall = async (
  ports: GatePorts,
  request: Request,
  server: { readonly kind: string; readonly key: string }
): Promise<Response | undefined> =>
  ports.trace('agent.mcp.gate', async (span) => {
    span.set('mcp.server.kind', server.kind);
    const keyProblem = badKey(server.key);
    if (!isServerKind(server.kind) || keyProblem !== undefined) {
      span.set('mcp.outcome', 'bad_request');
      return refused(
        400,
        keyProblem ?? `server.kind: "${server.kind}" is not a kind of server`
      );
    }
    span.set('mcp.server.key', server.key);
    const body = CallBody.safeParse(
      await request
        .clone()
        .json()
        .catch(() => undefined)
    );
    if (!body.success) {
      span.set('mcp.outcome', 'bad_request');
      return refused(400, 'a call is { tool, arguments }');
    }
    span.set('mcp.tool.name', body.data.tool);
    // The guards need the name (a mail server added by URL has only an id
    // for a key), so a call whose server can't be named doesn't go. A
    // stdio server's name is its key, from the image's catalog.
    const name =
      server.kind === 'stdio'
        ? { kind: 'named' as const, found: server.key }
        : await ports.serverName(server.kind, server.key).then(
            (found) => ({ kind: 'named' as const, found }),
            () => ({ kind: 'unknown' as const })
          );
    if (name.kind === 'unknown') {
      span.set('mcp.outcome', 'upstream_failed');
      return refused(503, "the agent couldn't look up the server's name");
    }
    if (name.found === undefined) {
      span.set('mcp.outcome', 'not_found');
      return refused(404, 'no such connected server');
    }
    const admitted = await admit(
      { ...ports, now: ports.clock.now() },
      {
        server: { ...server, name: name.found },
        tool: body.data.tool,
        input: body.data.arguments ?? {},
        wake: ports.wakeKey(request.headers.get(wakeHeader) || undefined),
        count: true,
      }
    );
    span.set('mcp.outcome', admitted.kind);
    if (admitted.kind === 'refused') return refused(403, admitted.reason);
    if (admitted.kind === 'unknown')
      return refused(503, "the agent couldn't read its call ledger");
    return undefined;
  });

/** The relay's gate: connected-app calls checked, other writes under `connected-apps` refused. */
export const gate =
  (ports: GatePorts) =>
  async (
    request: Request,
    raw: readonly string[]
  ): Promise<Response | undefined> => {
    // Compared decoded, so an escaped segment is the segment it spells.
    const path = raw.map(decoded);
    // Only the agent's own process reports the image's stdio catalog.
    if (
      request.method !== 'GET' &&
      path.some((segment) => segment?.toLowerCase().includes('stdio-servers'))
    )
      return refused(
        403,
        "only the agent reports its computer's stdio servers"
      );
    if (path[0] === stdioPrefix[0] && path[1] === stdioPrefix[1]) {
      const [, , name, last, ...more] = path;
      if (request.method !== 'POST') return undefined;
      if (name === undefined || last !== 'calls' || more.length > 0)
        return refused(
          404,
          'a stdio server takes calls at local/mcp-stdio/<name>/calls'
        );
      return gateCall(ports, request, { kind: 'stdio', key: name });
    }
    if (
      !path.some((segment) => segment?.toLowerCase().includes('connected-apps'))
    )
      return undefined;
    const plain = path.flatMap((segment) =>
      segment === undefined ? [] : [segment]
    );
    if (plain.length !== path.length)
      return refused(400, 'a server is named by its kind and key');
    if (request.method === 'GET' && under(plain, appsPrefix)) return undefined;
    const [, , , , kind, key, last, ...more] = plain;
    if (
      request.method === 'POST' &&
      under(plain, appsPrefix) &&
      last === 'calls' &&
      more.length === 0 &&
      kind !== undefined &&
      key !== undefined
    )
      return gateCall(ports, request, { kind, key });
    return refused(403, 'connected apps take listings and calls only');
  };
