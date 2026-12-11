/**
 * The agent's relay to Macro, for its scripts. A script runs in a process of
 * its own that never holds the agent's Macro key: its Macro client points
 * every service at this relay, on loopback, with a capability made fresh for
 * each run of the agent, and the relay makes the call with the real key. It
 * forwards plain HTTP API calls to the services it has an address for, and
 * one kind of websocket: a call's speech (`socketRoutes`). Nothing else, no
 * other host, and nothing about a call or a frame is logged.
 */
import { createHash, randomBytes, timingSafeEqual } from 'node:crypto';
import type { Hosts } from './addresses.ts';
import { anthropicRoute } from './children.ts';

/** The header a user API key travels in, both from the script and on to Macro. */
export const keyHeader = 'x-macro-user-api-key';

/**
 * The header that lets the vault answer a credential fetch with a value. Only
 * the agent's own process may send it (`capabilities/credentials`), so the
 * relay drops it from every script's call: a script can never fetch a value.
 */
export const credentialDeliveryHeader = 'x-macro-credential-delivery';

/**
 * The header naming the account-manager grant a request acts through. The
 * grant id isn't secret (every DM card carries it), so the relay drops it
 * from every script's call: a script acts only as the agent, never as a
 * person the agent manages. Only the account-manager proxy in the agent's own
 * process sets it.
 */
export const accountManagerGrantHeader = 'x-macro-account-manager-grant';

/** Headers that say who is calling: the script's are dropped, and only the agent's key goes on. */
const dropped = new Set([
  keyHeader,
  'authorization',
  'cookie',
  'host',
  'connection',
  'upgrade',
  'keep-alive',
  'proxy-authorization',
  'transfer-encoding',
  'content-length',
  credentialDeliveryHeader,
  accountManagerGrantHeader,
]);
const botHeaders = 'x-macro-bot-';

/** Compares two secrets in time that doesn't depend on where they differ. */
export const constantTimeEqual = (given: string, expected: string): boolean =>
  timingSafeEqual(
    createHash('sha256').update(given).digest(),
    createHash('sha256').update(expected).digest()
  );

/**
 * Set on every answer the relay gives itself, so a caller can tell the
 * relay's own refusal from the service's.
 */
export const relayRefusalHeader = 'x-muppet-relay-refusal';

const refuse = (status: number, text: string): Response =>
  new Response(`${text}\n`, { status, headers: { [relayRefusalHeader]: '1' } });

/**
 * Checks a request the relay is about to forward, in the agent's own
 * process: an answer to give instead, or undefined to forward it. `path` is
 * the relayed path's segments, empty ones dropped, its service first.
 */
export type Gate = (
  request: Request,
  path: readonly string[]
) => Promise<Response | undefined>;

const isUpgrade = (request: Request): boolean =>
  request.headers.has('upgrade') ||
  (request.headers.get('connection') ?? '').toLowerCase().includes('upgrade');

const decodedSegment = (segment: string): string | undefined => {
  try {
    return decodeURIComponent(segment);
  } catch {
    return undefined;
  }
};

/**
 * Whether a request targets the one-time account-manager token claim endpoint
 * (`POST .../account-managers/<id>/token`). Shared by the main relay and the
 * managed-account proxy so scripts can never retrieve a raw `mak_` token directly.
 * Macro answers 410 there now; kept until legacy manager keys are retired.
 */
export const isAccountManagerTokenClaim = (
  method: string,
  serviceSegments: readonly string[]
): boolean => {
  if (method.toUpperCase() !== 'POST') return false;
  const decoded = serviceSegments
    .filter((segment) => segment !== '')
    .map(decodedSegment);
  if (decoded.some((segment) => segment === undefined)) return true;
  const lower = decoded.map((segment) => (segment ?? '').toLowerCase());
  for (let index = 0; index + 2 < lower.length; index += 1)
    if (lower[index] === 'account-managers' && lower[index + 2] === 'token')
      return true;
  return false;
};

/** The real URL for a relayed path, or undefined if it names no service or leaves its own. */
const target = (
  targets: Hosts,
  url: URL
): { readonly service: string; readonly url: string } | undefined => {
  const [, first = '', ...rest] = url.pathname.split('/');
  const host = Object.entries(targets).find(([name]) => name === first);
  if (host === undefined) return undefined;
  const [service, base] = host;
  const path = rest.join('/');
  // An encoded or dotted segment could climb out of the service's own path.
  if (
    rest.some(
      (segment) => /^(\.|%2e)+$/i.test(segment) || /%2f|%5c/i.test(segment)
    )
  )
    return undefined;
  if (base === undefined) return undefined;
  return {
    service,
    url: `${base.replace(/\/+$/, '')}/${path}${url.search}`,
  };
};

const bearer = (request: Request): string =>
  /^Bearer (.+)$/.exec(request.headers.get('authorization') ?? '')?.[1] ?? '';

/** A model request on to the Anthropic gateway, with the gateway's real token. */
const forwardAnthropic = async ({
  request,
  url,
  capability,
  anthropic,
  send,
  equal,
}: {
  readonly request: Request;
  readonly url: URL;
  readonly capability: string;
  readonly anthropic:
    | { readonly url: string; readonly token: string }
    | undefined;
  readonly send: (request: Request) => Promise<Response>;
  readonly equal: (given: string, expected: string) => boolean;
}): Promise<Response> => {
  if (!equal(bearer(request), capability))
    return refuse(401, 'the relay needs its capability');
  if (anthropic === undefined)
    return refuse(
      404,
      'the relay has no Anthropic gateway (not Macro-credits mode)'
    );
  const rest = url.pathname.split('/').slice(2);
  if (
    rest.some(
      (segment) => /^(\.|%2e)+$/i.test(segment) || /%2f|%5c/i.test(segment)
    )
  )
    return refuse(404, 'the relay has no address for that path');
  const headers = new Headers();
  for (const [name, value] of request.headers)
    if (!dropped.has(name) && name !== 'x-api-key') headers.set(name, value);
  headers.set('authorization', `Bearer ${anthropic.token}`);
  const hasBody = request.method !== 'GET' && request.method !== 'HEAD';
  try {
    return await send(
      new Request(
        `${anthropic.url.replace(/\/+$/, '')}/${rest.join('/')}${url.search}`,
        {
          method: request.method,
          headers,
          body: hasBody ? await request.arrayBuffer() : undefined,
          redirect: 'manual',
        }
      )
    );
  } catch {
    return refuse(502, "the relay couldn't reach the Anthropic gateway");
  }
};

/** A Gemini model call: the model in the path, as Google's API takes it. */
const geminiRoute =
  /^google\/v1beta\/models\/[a-z0-9.-]+:(?:generateContent|streamGenerateContent)$/;

/**
 * The one query a brain route keeps: Gemini's `alt=sse`, which asks for a
 * stream as server-sent events. Any other query (Google's `key` above all)
 * is refused, so no credential rides in a URL.
 */
const brainQuery = (route: string, url: URL): string | undefined => {
  if (url.search === '') return '';
  return geminiRoute.test(route) && url.search === '?alt=sse'
    ? url.search
    : undefined;
};

/**
 * The capability a brain call presents: a bearer token, or Gemini's
 * `x-goog-api-key`, which Google's client sends its key as.
 */
const brainCapability = (request: Request): string =>
  bearer(request) || (request.headers.get('x-goog-api-key') ?? '');

/**
 * The harness's brain routes a script may use, exactly: the CAPTCHA
 * solver's runs, its model (Kimi on Fireworks) and its solves, and the
 * teammate's own brain on OpenAI (Responses) and Gemini, and its wake and
 * work log routes. The harness
 * accepts a CAPTCHA model call or a solve only under a live run of the
 * agent's. On the relay each is `/brain/<path>`, upstream `<brain>/<path>`,
 * POST only.
 */
export const brainRoutes = [
  /^fireworks\/v1\/chat\/completions$/,
  /^captcha\/runs$/,
  /^captcha\/runs\/[0-9a-f-]{36}\/end$/,
  /^captcha\/solve$/,
  /^openai\/v1\/responses$/,
  geminiRoute,
  /^teammate\/wakes\/[0-9a-f-]{36}\/finish$/,
  /^teammate\/work-log$/,
] as const;

const brainPrefix = 'brain';

/** A request to one of `brainRoutes`, on with the agent's key as the bearer token. */
const forwardBrain = async ({
  request,
  url,
  capability,
  apiKey,
  brain,
  send,
  equal,
}: {
  readonly request: Request;
  readonly url: URL;
  readonly capability: string;
  readonly apiKey: string;
  readonly brain: string | undefined;
  readonly send: (request: Request) => Promise<Response>;
  readonly equal: (given: string, expected: string) => boolean;
}): Promise<Response> => {
  if (!equal(brainCapability(request), capability))
    return refuse(401, 'the relay needs its capability');
  const path = url.pathname.split('/').slice(2).join('/');
  const route = brainRoutes.some((known) => known.test(path))
    ? path
    : undefined;
  if (route === undefined || brain === undefined)
    return refuse(404, 'the relay has no address for that path');
  if (request.method !== 'POST') return refuse(405, 'a brain route takes POST');
  const query = brainQuery(route, url);
  if (query === undefined)
    return refuse(400, 'a brain route takes no query but Gemini’s alt=sse');
  const headers = new Headers();
  for (const [name, value] of request.headers)
    if (
      !dropped.has(name) &&
      name !== 'x-api-key' &&
      name !== 'x-goog-api-key' &&
      !name.startsWith(botHeaders)
    )
      headers.set(name, value);
  headers.set('authorization', `Bearer ${apiKey}`);
  try {
    return await send(
      new Request(`${brain.replace(/\/+$/, '')}/${route}${query}`, {
        method: 'POST',
        headers,
        body: await request.arrayBuffer(),
        redirect: 'manual',
      })
    );
  } catch {
    return refuse(502, "the relay couldn't reach the brain gateway");
  }
};

/** The relay's first path segment for routes this process serves itself (`LocalRoutes`). */
export const localPrefix = 'local';

/**
 * Routes the agent's own process serves to its scripts over the relay, behind
 * the same capability: `/local/<name>/...` goes to the handler named `name`.
 * Read on every request, so an area can add one after the relay started.
 */
export type LocalRoutes = (
  name: string
) => ((request: Request) => Promise<Response>) | undefined;

export const relayHandler =
  ({
    targets,
    capability,
    apiKey,
    fetch: send,
    equal,
    anthropic,
    brain,
    local,
    gate,
  }: {
    /** Each service's real host. */
    readonly targets: Hosts;
    /** What a script must present as its key. */
    readonly capability: string;
    /** The agent's real Macro key. */
    readonly apiKey: string;
    readonly fetch: (request: Request) => Promise<Response>;
    readonly equal: (given: string, expected: string) => boolean;
    /** The Anthropic gateway and its token, in Macro-credits mode. */
    readonly anthropic?: { readonly url: string; readonly token: string };
    /** The harness's brain routes (`Addresses.brain`). */
    readonly brain?: string;
    /** What this process serves its scripts itself. */
    readonly local?: LocalRoutes;
    /** What every request passes first (`capabilities/mcp/gate.ts`): the guards and caps of connected apps. */
    readonly gate: Gate;
  }) =>
  async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    // OpenCode and Pi's OpenAI client present the capability as their key,
    // a bearer token; Pi's Gemini client as `x-goog-api-key`.
    if (url.pathname.split('/')[1] === brainPrefix)
      return forwardBrain({
        request,
        url,
        capability,
        apiKey,
        brain,
        send,
        equal,
      });
    // A client presents the capability as a bearer token (Anthropic's SDKs send it so).
    if (url.pathname.split('/')[1] === anthropicRoute)
      return forwardAnthropic({
        request,
        url,
        capability,
        anthropic,
        send,
        equal,
      });
    if (!equal(request.headers.get(keyHeader) ?? '', capability))
      return refuse(401, 'the relay needs its capability');
    if (isUpgrade(request))
      return refuse(403, 'the relay forwards HTTP API calls only');
    // The gate sees every request, the routes this process serves included.
    const answered = await gate(
      request,
      url.pathname.split('/').filter((segment) => segment !== '')
    );
    if (answered !== undefined) return answered;
    const [, first, name = ''] = url.pathname.split('/');
    if (first === localPrefix) {
      const route = local?.(name);
      return route === undefined
        ? refuse(404, 'this agent serves nothing there')
        : route(request);
    }
    if (
      isAccountManagerTokenClaim(
        request.method,
        url.pathname
          .split('/')
          .filter((segment) => segment !== '')
          .slice(1)
      )
    )
      return refuse(
        403,
        'scripts cannot claim an account manager token directly; use the account-manager capability'
      );
    const found = target(targets, new URL(request.url));
    if (found === undefined)
      return refuse(404, 'the relay has no address for that path');
    const headers = new Headers();
    for (const [name, value] of request.headers)
      if (!dropped.has(name) && !name.startsWith(botHeaders))
        headers.set(name, value);
    headers.set(keyHeader, apiKey);
    const hasBody = request.method !== 'GET' && request.method !== 'HEAD';
    try {
      return await send(
        new Request(found.url, {
          method: request.method,
          headers,
          body: hasBody ? await request.arrayBuffer() : undefined,
          redirect: 'manual',
        })
      );
    } catch {
      return refuse(502, `the relay couldn't reach ${found.service}`);
    }
  };

/**
 * The only websockets the relay carries: a call's speech, which the agent
 * harness's speech gateway (`Addresses.speech`) proxies to LiveKit Inference
 * with the agent's key. On the relay a socket is `/speech/stt` or
 * `/speech/tts`, and upstream `<speech>/stt` or `<speech>/tts`; each takes one
 * model, which the relay sets itself.
 */
export const socketRoutes = [
  {
    path: 'speech/stt',
    upstream: 'stt',
    model: 'deepgram/nova-3',
  },
  {
    path: 'speech/tts',
    upstream: 'tts',
    model: 'deepgram/aura-2',
  },
] as const;

/** Where a relayed socket goes, and the headers it is opened with. */
export type SocketTarget = {
  readonly url: string;
  readonly headers: Readonly<Record<string, string>>;
};

/** Trace context is the one thing of the caller's that goes on with a socket. */
const traceHeaders = ['traceparent', 'tracestate'];

const asSocket = (url: string): string =>
  url.replace(/^https:/, 'wss:').replace(/^http:/, 'ws:');

/**
 * Whether a websocket upgrade may be relayed, and where: the capability
 * first, as for HTTP; then a GET to exactly one of `socketRoutes`, which
 * goes to the speech gateway. Upstream it carries the agent's key
 * as a bearer token, which is how the speech gateway authenticates, and the
 * caller's trace context; nothing else of the caller's, and none of its query.
 */
export const socketTarget =
  ({
    speech,
    capability,
    apiKey,
    equal,
  }: {
    /** The speech gateway (`Addresses.speech`). */
    readonly speech: string;
    readonly capability: string;
    readonly apiKey: string;
    readonly equal: (given: string, expected: string) => boolean;
  }) =>
  (request: Request): SocketTarget | Response => {
    if (!equal(request.headers.get(keyHeader) ?? '', capability))
      return refuse(401, 'the relay needs its capability');
    if (request.method !== 'GET')
      return refuse(405, 'a relayed socket opens with GET');
    const { pathname } = new URL(request.url);
    const route = socketRoutes.find(({ path }) => pathname === `/${path}`);
    if (route === undefined)
      return refuse(403, "the relay carries only a call's speech sockets");
    const headers: Record<string, string> = {
      authorization: `Bearer ${apiKey}`,
    };
    for (const name of traceHeaders) {
      const value = request.headers.get(name);
      if (value !== null) headers[name] = value;
    }
    const url = new URL(`${speech.replace(/\/+$/, '')}/${route.upstream}`);
    url.searchParams.set('model', route.model);
    return { url: asSocket(url.href), headers };
  };

/** What the relay keeps per relayed socket: where it goes, and its upstream once open. */
type Socket = SocketTarget & {
  upstream?: WebSocket;
  /** What the caller sent before upstream opened. */
  readonly early: (string | Buffer)[];
};

export type Relay = {
  /** Its loopback origin, e.g. `http://127.0.0.1:41234`. A service is at `${url}/${service}`. */
  readonly url: string;
  /** The capability a script presents as its key. */
  readonly token: string;
  readonly stop: () => void;
};

/**
 * How the child hears that upstream refused or broke the socket: never as a
 * normal close, which a call would take as the end of speech.
 */
const upstreamFailed = 1011;
const upstreamFailedReason = 'speech upstream failed';

/** Codes an endpoint may send itself; anything else (1006: no close frame) means upstream failed. */
const sendable = (code: number): boolean =>
  code === 1000 || (code >= 3000 && code <= 4999);

const capabilityBytes = 32;
const loopback = '127.0.0.1';

/** Starts the relay on a random loopback port, with a fresh capability. */
export const startRelay = ({
  targets,
  speech,
  brain,
  apiKey,
  anthropic,
  local,
  gate,
}: {
  readonly targets: Hosts;
  /** What this process serves its scripts itself. */
  readonly local?: LocalRoutes;
  /** The speech gateway (`Addresses.speech`), where a call's speech goes. */
  readonly speech: string;
  /** The harness's brain routes (`Addresses.brain`). */
  readonly brain?: string;
  readonly apiKey: string;
  readonly anthropic?: { readonly url: string; readonly token: string };
  /** What every request passes first (`capabilities/mcp/gate.ts`): the guards and caps of connected apps. */
  readonly gate: Gate;
}): Relay => {
  const token = randomBytes(capabilityBytes).toString('hex');
  const http = relayHandler({
    targets,
    capability: token,
    apiKey,
    anthropic,
    brain,
    local,
    gate,
    // As it came: Bun decodes a compressed answer but keeps its
    // content-encoding, so the caller would decode it twice.
    fetch: (request) => fetch(request, { decompress: false }),
    equal: constantTimeEqual,
  });
  const socket = socketTarget({
    speech,
    capability: token,
    apiKey,
    equal: constantTimeEqual,
  });
  const server = Bun.serve<Socket>({
    hostname: loopback,
    port: 0,
    fetch: (request, server) => {
      // A local route (a browser step) may be quiet for longer than Bun's
      // idle timeout while it waits its turn and runs: it ends on its own.
      if (new URL(request.url).pathname.startsWith(`/${localPrefix}/`))
        server.timeout(request, 0);
      if (!isUpgrade(request)) return http(request);
      const target = socket(request);
      if (target instanceof Response) return target;
      return server.upgrade(request, { data: { ...target, early: [] } })
        ? undefined
        : refuse(400, 'not a websocket upgrade');
    },
    websocket: {
      open: (client) => {
        const upstream = new WebSocket(client.data.url, {
          headers: client.data.headers,
        });
        upstream.binaryType = 'arraybuffer';
        client.data.upstream = upstream;
        upstream.addEventListener('open', () => {
          for (const message of client.data.early.splice(0))
            upstream.send(message);
        });
        upstream.addEventListener('message', ({ data }) => {
          if (typeof data === 'string' || data instanceof ArrayBuffer)
            client.send(data);
        });
        upstream.addEventListener('close', ({ code, reason }) =>
          sendable(code)
            ? client.close(code, reason)
            : client.close(upstreamFailed, upstreamFailedReason)
        );
        upstream.addEventListener('error', () =>
          client.close(upstreamFailed, upstreamFailedReason)
        );
      },
      message: (client, message) => {
        const upstream = client.data.upstream;
        if (upstream?.readyState === WebSocket.OPEN) upstream.send(message);
        else client.data.early.push(message);
      },
      close: (client) => {
        client.data.upstream?.close();
      },
    },
  });
  return {
    url: `http://${loopback}:${server.port}`,
    token,
    stop: () => {
      server.stop(true);
    },
  };
};
