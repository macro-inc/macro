// The one origin a test's browser talks to: the built web app, the stack's
// email and document storage services behind the path prefixes the app uses,
// and an answer for the few other services the app asks at startup.
//
// The services trust the internal headers a gateway adds after it has checked
// a session; the front adds them for the test's signed-in user, which is how
// the browser is signed in without an authentication service.

import { existsSync, readFileSync, statSync } from 'node:fs';
import {
  createServer,
  type IncomingMessage,
  type Server,
  type ServerResponse,
} from 'node:http';
import type { AddressInfo } from 'node:net';
import { connect } from 'node:net';
import { extname, join } from 'node:path';
import type { Duplex } from 'node:stream';
import { connect as connectSecurely } from 'node:tls';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import type { CatalogPage } from '../../../src/lib/service-clients/service-cognition/generated/schemas/catalogPage';
import type { Connector } from '../../../src/lib/service-clients/service-cognition/generated/schemas/connector';
import { flagPigAnswer, suiteFlags } from '../../flagpig-fake';
import { developmentAuthority, STACK_ADDRESS_FAMILY, send } from './http';

export const DIST =
  process.env.EMAIL_E2E_DIST ??
  fileURLToPath(new URL('../../../dist', import.meta.url));

export type SignedInUser = {
  email: string;
  macroUserId: string;
  fusionUserId: string;
  /**
   * The session cookies of a user signed in at the local stack's
   * authentication service. Absent on a stack of the test's own, where the
   * front vouches for the user as a gateway would.
   */
  cookie?: string;
};

export type FrontOptions = {
  /** The built bundle (`apps/web/dist`). */
  dist: string;
  /** The stack's `email_service`. */
  emailUrl: string;
  /** The stack's `document_storage_service`. */
  documentStorageUrl: string;
  /** The DSS origin for upgrades, which the HTTP recording proxy cannot relay. */
  documentStorageSocketOrigin?: string | null;
  internalApiKey: string;
  user: SignedInUser;
  /**
   * The local stack's proxy. With it, every request that is not for one of
   * the bundle's files goes to the proxy, as the signed-in user's session,
   * and nothing is answered here.
   */
  proxyUrl?: string;
};

/** A request the front answered itself or could not answer. */
export type FrontRequest = { method: string; path: string; status: number };

/**
 * A request that reached the front, for the coverage evidence: a service
 * answered it, a stub did, or nothing did. `path` is the path within the
 * service for a service's request and the whole path otherwise.
 */
export type RecordedRequest = {
  /** `stack`: a service of the local stack other than these two. */
  answeredBy: 'email' | 'dss' | 'stack' | 'stub' | 'nothing';
  /** The test asked, not the app: it carried `FROM_TEST`. */
  fromTest: boolean;
  /** `WS` for a message sent over a service's websocket. */
  method: string;
  path: string;
  /** 500 for a GraphQL answer that carries errors, whatever its status. */
  status: number;
  /** The GraphQL operations in the request's body. */
  operations: string[];
};

/** Answers a request the services do not: return `undefined` to pass. */
export type Stub = (request: {
  method: string;
  path: string;
  query: URLSearchParams;
  body: string;
}) => { status?: number; json: unknown } | undefined;

/**
 * A stream of the app's streamed cache sync (`POST /dss/items/soup/graphql/stream`),
 * which fills the cache in the background instead of the paged backfill's
 * `…Backfill` requests when the `enable-streamed-cache-sync` flag is on (it is
 * on in the development build the suite serves). The front reads a stream
 * whole before it passes it on.
 */
export type SyncStream = {
  /** The pass the app asked for: `first` or `second`. */
  pass: string;
  /** The stream's lines (`docs/architecture/streamed-cache-sync.md`). */
  lines: { type: string; lane?: string; reason?: string; response?: unknown }[];
};

export type Front = {
  origin: string;
  /** Requests no service or stub answered. A test can assert it is empty. */
  unanswered: FrontRequest[];
  /** Every request that was not for one of the bundle's files. */
  requests: RecordedRequest[];
  /** The streamed cache sync's streams, in the order they ended. */
  syncStreams: SyncStream[];
  /** Adds a stub ahead of the built-in ones. */
  stub(stub: Stub): void;
  /**
   * Keeps the requests `matches` picks from the services until `release`,
   * as a slow connection would.
   */
  hold(matches: (request: { method: string; path: string }) => boolean): {
    held: () => number;
    release: () => void;
  };
  close(): Promise<void>;
};

/**
 * The front each test's page talks to, and how many of its sync streams had
 * ended when the page last navigated, for helpers that are given the page.
 */
const PAGE_FRONTS = new WeakMap<
  object,
  { front: Front; streamsBefore: number }
>();

/**
 * Records that `page` is served by `front`. A navigation starts the page's
 * sync over, so streams that ended before it no longer count for it.
 */
export function servesPage(front: Front, page: Page): void {
  const served = { front, streamsBefore: 0 };
  PAGE_FRONTS.set(page, served);
  page.on('framenavigated', (frame) => {
    if (frame === page.mainFrame())
      served.streamsBefore = front.syncStreams.length;
  });
}

/** The streams of the streamed cache sync that `page`'s front passed on
 * since the page last navigated. */
export function syncStreamsOf(page: object): readonly SyncStream[] {
  const served = PAGE_FRONTS.get(page);
  return served?.front.syncStreams.slice(served.streamsBefore) ?? [];
}

/**
 * Whether the streamed cache sync filled the cache since the page last
 * navigated: a stream of its second (last) pass ended complete with no
 * failed lane, so every lane has run.
 */
export function streamedSyncFinished(page: object): boolean {
  return syncStreamsOf(page).some(
    ({ pass, lines }) =>
      pass === 'second' &&
      lines.at(-1)?.type === 'end' &&
      lines.at(-1)?.reason === 'complete' &&
      !lines.some(({ type }) => type === 'laneError')
  );
}

/** Whether a page of the streamed sync's `lane` listed `entityId`. */
export function streamedSyncListed(
  page: object,
  lane: string,
  entityId: string
): boolean {
  return syncStreamsOf(page).some(({ lines }) =>
    lines.some(
      (line) =>
        line.type === 'page' &&
        line.lane === lane &&
        JSON.stringify(line.response).includes(entityId)
    )
  );
}

/** Whether `path` is the streamed cache sync's (on a service or the front). */
export function isSyncStreamPath(path: string): boolean {
  return path.endsWith('/soup/graphql/stream');
}

function syncStream(request: string, answer: string): SyncStream {
  let pass = '';
  try {
    pass = String((JSON.parse(request) as { pass?: unknown }).pass ?? '');
  } catch {
    // Not a sync request the app would send; recorded without a pass.
  }
  const lines = answer
    .split('\n')
    .filter((line) => line.trim() !== '')
    .flatMap((line) => {
      try {
        return [JSON.parse(line) as SyncStream['lines'][number]];
      } catch {
        return [];
      }
    });
  return { pass, lines };
}

const MIME: Record<string, string> = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.mjs': 'text/javascript',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.map': 'application/json',
  '.txt': 'text/plain',
};

// The cache worker's wasm needs cross-origin isolation.
const ISOLATION = {
  'cross-origin-opener-policy': 'same-origin',
  'cross-origin-embedder-policy': 'credentialless',
  'cross-origin-resource-policy': 'cross-origin',
};

const files = new Map<string, Buffer>();
function file(path: string): Buffer {
  let body = files.get(path);
  if (!body) {
    body = readFileSync(path);
    files.set(path, body);
  }
  return body;
}

function isFile(path: string): boolean {
  return existsSync(path) && statSync(path).isFile();
}

/** One of the bundle's files, as the front answers a request for it. */
export type BundleFile = { body: Buffer; headers: Record<string, string> };

/**
 * The bundle's file for a path, or its page for any other path of the app;
 * nothing for a path that is not the app's. Read once and kept: every test
 * of a worker loads the same files.
 */
export function bundleFile(dist: string, path: string): BundleFile | undefined {
  const found = [
    join(dist, path),
    join(dist, path.replace(/^\/app\//, '/')),
  ].find(isFile);
  if (found) {
    return {
      body: file(found),
      headers: {
        ...ISOLATION,
        'content-type': MIME[extname(found)] ?? 'application/octet-stream',
      },
    };
  }
  if (path === '/' || path === '/app' || path.startsWith('/app/')) {
    return {
      body: file(join(dist, 'index.html')),
      headers: { ...ISOLATION, 'content-type': 'text/html' },
    };
  }
  return undefined;
}

/** What the gateway adds to a request it has authenticated. */
function internalHeaders(options: FrontOptions): Record<string, string> {
  return {
    'x-internal-auth-key': options.internalApiKey,
    'x-internal-macro-user-id': options.user.macroUserId,
    'x-internal-fusionauth-user-id': options.user.fusionUserId,
  };
}

/** The service a path prefix belongs to, and the path within it. */
function upstream(
  options: FrontOptions,
  path: string
): { service: 'email' | 'dss'; base: string; path: string } | undefined {
  const services: ['email' | 'dss', string][] = [
    ['email', options.emailUrl],
    ['dss', options.documentStorageUrl],
  ];
  for (const [service, base] of services) {
    const prefix = `/${service}`;
    if (path === prefix || path.startsWith(`${prefix}/`)) {
      return { service, base, path: path.slice(prefix.length) || '/' };
    }
  }
  return undefined;
}

/** Whether a GraphQL answer, single or batched, carries errors. */
export function graphqlFailed(answer: string): boolean {
  if (!answer.includes('"errors"')) return false;
  let parsed: unknown;
  try {
    parsed = JSON.parse(answer);
  } catch {
    return false;
  }
  return [parsed].flat().some((each) => {
    if (typeof each !== 'object' || each === null) return false;
    const { errors } = each as Record<string, unknown>;
    return Array.isArray(errors) && errors.length > 0;
  });
}

/** The names of the GraphQL operations in a request body or socket message. */
export function graphqlOperations(body: string): string[] {
  if (!body.includes('"query"')) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(body);
  } catch {
    return [];
  }
  const names: string[] = [];
  const visit = (value: unknown) => {
    if (Array.isArray(value)) return value.forEach(visit);
    if (typeof value !== 'object' || value === null) return;
    const { operationName, query, payload } = value as Record<string, unknown>;
    // A socket message carries the operation in its payload.
    if (payload !== undefined) visit(payload);
    if (typeof query !== 'string') return;
    const name =
      typeof operationName === 'string'
        ? operationName
        : /^\s*(?:query|mutation|subscription)\s+(\w+)/.exec(query)?.[1];
    if (name) names.push(name);
  };
  visit(parsed);
  return names;
}

/**
 * Reads the text messages a browser sends over a websocket out of the bytes
 * it writes: unmasks each frame and joins a message's fragments.
 */
export function socketMessages(onMessage: (text: string) => void) {
  let pending: Buffer = Buffer.alloc(0);
  let fragments: Buffer[] = [];
  let text = false;
  return (chunk: Buffer) => {
    pending = pending.length ? Buffer.concat([pending, chunk]) : chunk;
    for (;;) {
      if (pending.length < 2) return;
      const opcode = pending[0] & 0x0f;
      const final = (pending[0] & 0x80) !== 0;
      const masked = (pending[1] & 0x80) !== 0;
      let length = pending[1] & 0x7f;
      let offset = 2;
      if (length === 126) {
        if (pending.length < 4) return;
        length = pending.readUInt16BE(2);
        offset = 4;
      } else if (length === 127) {
        if (pending.length < 10) return;
        length = Number(pending.readBigUInt64BE(2));
        offset = 10;
      }
      const key = masked ? offset : -1;
      if (masked) offset += 4;
      if (pending.length < offset + length) return;
      const payload = Buffer.from(pending.subarray(offset, offset + length));
      if (masked) {
        for (let i = 0; i < payload.length; i++) {
          payload[i] ^= pending[key + (i % 4)];
        }
      }
      pending = pending.subarray(offset + length);
      // Control frames (close, ping, pong) may come between fragments.
      if (opcode >= 0x8) continue;
      if (opcode !== 0) {
        text = opcode === 1;
        fragments = [];
      }
      fragments.push(payload);
      if (!final) continue;
      if (text) onMessage(Buffer.concat(fragments).toString('utf8'));
      fragments = [];
    }
  };
}

/**
 * The header of a request the test makes itself, so that what the test asks
 * is not taken for something the app did.
 */
export const FROM_TEST = 'x-email-e2e-from-test';

const HOP_BY_HOP = new Set([
  'connection',
  'keep-alive',
  'transfer-encoding',
  'content-length',
  'content-encoding',
  'host',
]);

async function readBody(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

/**
 * The flags the suite's bundle reads from its flagPig at `/flagpig` (the
 * full-stack tier reads the local stack's). Suggestions are off: they replace
 * the suggested actions of Home that the suite covers.
 */
const FLAGS = suiteFlags(
  { 'enable-suggestions': false, 'enable-crm-phone-numbers': true },
  true
);

function builtInStubs(options: FrontOptions): Stub {
  const { user } = options;
  return ({ method, path }) => {
    const flags = method === 'GET' ? flagPigAnswer(path, FLAGS) : undefined;
    if (flags) return { status: flags.status, json: flags.body };
    if (method === 'GET' && path === '/cognition/connectors') {
      return { json: [] satisfies Connector[] };
    }
    if (method === 'GET' && path === '/cognition/connectors/catalog') {
      return { json: { apps: [], nextCursor: null } satisfies CatalogPage };
    }
    if (path === '/auth/user/legacy_user_permissions') {
      return {
        json: {
          userId: user.macroUserId,
          email: user.email,
          name: user.email.split('@')[0],
          permissions: [],
          licenseStatus: 'active',
          tutorialComplete: true,
          group: null,
          hasChromeExt: false,
          hasTrialed: true,
          aiDataConsent: true,
          referralCode: null,
          createdAt: '2026-01-01T00:00:00Z',
        },
      };
    }
    if (path === '/auth/user/me') {
      return {
        json: {
          user_id: user.macroUserId,
          permissions: [],
          organization_id: null,
        },
      };
    }
    if (path === '/auth/jwt/refresh') return { json: {} };
    return undefined;
  };
}

/**
 * The cookies a request to the stack carries: the browser's own, and the
 * signed-in user's session while the browser holds none.
 */
function sessionCookies(
  options: FrontOptions,
  request: IncomingMessage
): string | undefined {
  const own = request.headers.cookie;
  if (own?.includes('access-token=')) return own;
  const session = options.user.cookie;
  if (!session) return own;
  return own ? `${own}; ${session}` : session;
}

/** Passes a request on to the local stack's proxy and answers what it did. */
async function throughProxy(
  options: FrontOptions,
  request: IncomingMessage,
  url: URL,
  body: Buffer
): Promise<{
  status: number;
  headers: Record<string, string | string[]>;
  body: Buffer;
}> {
  const headers: Record<string, string> = {};
  for (const [name, value] of Object.entries(request.headers)) {
    if (HOP_BY_HOP.has(name) || name === FROM_TEST) continue;
    // Uncompressed, so a GraphQL answer can be read for its errors.
    if (name === 'accept-encoding' || name === 'cookie') continue;
    if (typeof value === 'string') headers[name] = value;
  }
  const cookie = sessionCookies(options, request);
  if (cookie) headers.cookie = cookie;
  const method = request.method ?? 'GET';
  const answer = await send(`${options.proxyUrl}${url.pathname}${url.search}`, {
    method,
    headers,
    body: method === 'GET' || method === 'HEAD' ? undefined : body,
  });
  const answered: Record<string, string | string[]> = { ...ISOLATION };
  for (const [name, value] of Object.entries(answer.headers)) {
    if (HOP_BY_HOP.has(name) || value === undefined) continue;
    answered[name] = value;
  }
  // A redirect to the app is a redirect to this front, where the app is.
  const to = answered.location;
  if (typeof to === 'string' && to.startsWith(`${options.proxyUrl}/app`)) {
    answered.location = `http://${request.headers.host}${to.slice(options.proxyUrl?.length)}`;
  }
  return { status: answer.status, headers: answered, body: answer.body };
}

export async function startFront(options: FrontOptions): Promise<Front> {
  const unanswered: FrontRequest[] = [];
  const requests: RecordedRequest[] = [];
  // The stack's own services answer what the built-in stubs stand in for.
  const stubs: Stub[] = options.proxyUrl ? [] : [builtInStubs(options)];
  const syncStreams: SyncStream[] = [];
  const holds: {
    matches: (request: { method: string; path: string }) => boolean;
    waiting: (() => void)[];
    released: boolean;
  }[] = [];

  const handle = async (request: IncomingMessage, response: ServerResponse) => {
    const url = new URL(request.url ?? '/', 'http://front');
    const path = url.pathname;
    const method = request.method ?? 'GET';

    for (const gate of holds) {
      if (gate.released || !gate.matches({ method, path })) continue;
      await new Promise<void>((resolve) => gate.waiting.push(resolve));
    }

    if (method === 'GET') {
      const found = bundleFile(options.dist, path);
      if (found) {
        response.writeHead(200, found.headers);
        response.end(found.body);
        return;
      }
    }

    const body = await readBody(request);
    const fromTest = request.headers[FROM_TEST] !== undefined;

    for (const stub of stubs) {
      const answer = stub({
        method,
        path,
        query: url.searchParams,
        body: body.toString('utf8'),
      });
      if (answer) {
        requests.push({
          answeredBy: 'stub',
          fromTest,
          method,
          path,
          status: answer.status ?? 200,
          operations: graphqlOperations(body.toString('utf8')),
        });
        response.writeHead(answer.status ?? 200, {
          ...ISOLATION,
          'content-type': 'application/json',
        });
        response.end(JSON.stringify(answer.json));
        return;
      }
    }

    if (options.proxyUrl) {
      const answered = await throughProxy(options, request, url, body);
      if (isSyncStreamPath(path))
        syncStreams.push(
          syncStream(body.toString('utf8'), answered.body.toString('utf8'))
        );
      const operations = graphqlOperations(body.toString('utf8'));
      const failed =
        operations.length > 0 && graphqlFailed(answered.body.toString('utf8'));
      const service = upstream(options, path);
      requests.push({
        answeredBy: service?.service ?? 'stack',
        fromTest,
        method,
        path: service?.path ?? path,
        status: failed ? 500 : answered.status,
        operations,
      });
      response.writeHead(answered.status, answered.headers);
      response.end(answered.body);
      return;
    }

    const target = upstream(options, path);
    if (target) {
      const headers: Record<string, string> = {};
      for (const [name, value] of Object.entries(request.headers)) {
        if (HOP_BY_HOP.has(name) || name.startsWith('x-internal-')) continue;
        if (name === FROM_TEST) continue;
        if (typeof value === 'string') headers[name] = value;
      }
      Object.assign(headers, internalHeaders(options));
      const answer = await fetch(`${target.base}${target.path}${url.search}`, {
        method,
        headers,
        body: method === 'GET' || method === 'HEAD' ? undefined : body,
        redirect: 'manual',
      });
      const answerHeaders: Record<string, string> = { ...ISOLATION };
      answer.headers.forEach((value, name) => {
        if (!HOP_BY_HOP.has(name)) answerHeaders[name] = value;
      });
      const answered = Buffer.from(await answer.arrayBuffer());
      if (isSyncStreamPath(path))
        syncStreams.push(
          syncStream(body.toString('utf8'), answered.toString('utf8'))
        );
      const operations = graphqlOperations(body.toString('utf8'));
      const failed =
        operations.length > 0 && graphqlFailed(answered.toString('utf8'));
      requests.push({
        answeredBy: target.service,
        fromTest,
        method,
        path: target.path,
        status: failed ? 500 : answer.status,
        operations,
      });
      response.writeHead(answer.status, answerHeaders);
      response.end(answered);
      return;
    }

    unanswered.push({ method, path, status: 404 });
    requests.push({
      answeredBy: 'nothing',
      fromTest,
      method,
      path,
      status: 404,
      operations: graphqlOperations(body.toString('utf8')),
    });
    response.writeHead(404, {
      ...ISOLATION,
      'content-type': 'application/json',
    });
    response.end('{}');
  };

  const server: Server = createServer(async (request, response) => {
    try {
      await handle(request, response);
    } catch (error: unknown) {
      unanswered.push({
        method: request.method ?? 'GET',
        path: request.url ?? '/',
        status: 502,
      });
      if (!response.headersSent) response.writeHead(502, ISOLATION);
      response.end(String(error));
    }
  });

  // A websocket to a service is piped through with the same headers; on a
  // stack of the test's own the others are answered in the browser (see
  // `relayGateway`), and on the local stack every one goes to its proxy.
  server.on('upgrade', (request: IncomingMessage, socket: Duplex, head) => {
    const url = new URL(request.url ?? '/', 'http://front');
    const known = upstream(options, url.pathname);
    const target = options.proxyUrl
      ? {
          service: known?.service ?? ('stack' as const),
          base: options.proxyUrl,
          path: url.pathname,
          recorded: known?.path ?? url.pathname,
        }
      : known && {
          ...known,
          base:
            known.service === 'dss'
              ? (options.documentStorageSocketOrigin ?? known.base)
              : known.base,
          recorded: known.path,
        };
    if (!target) {
      socket.destroy();
      return;
    }
    const base = new URL(target.base);
    const piped = () => {
      const lines = [
        `GET ${target.path}${url.search} HTTP/1.1`,
        `host: ${base.host}`,
      ];
      for (const [name, value] of Object.entries(request.headers)) {
        if (name === 'host' || name.startsWith('x-internal-')) continue;
        // Uncompressed, so the operations the browser sends can be read.
        if (name === 'sec-websocket-extensions') continue;
        if (options.proxyUrl && name === 'cookie') continue;
        if (typeof value === 'string') lines.push(`${name}: ${value}`);
      }
      if (options.proxyUrl) {
        const cookie = sessionCookies(options, request);
        if (cookie) lines.push(`cookie: ${cookie}`);
      } else {
        for (const [name, value] of Object.entries(internalHeaders(options))) {
          lines.push(`${name}: ${value}`);
        }
      }
      service.write(`${lines.join('\r\n')}\r\n\r\n`);
      if (head.length > 0) service.write(head);
      service.pipe(socket);
      socket.pipe(service);
      const read = socketMessages((message) => {
        const operations = graphqlOperations(message);
        if (operations.length === 0) return;
        requests.push({
          answeredBy: target.service,
          fromTest: false,
          method: 'WS',
          path: target.recorded,
          status: 101,
          operations,
        });
      });
      if (head.length > 0) read(head);
      socket.on('data', read);
    };
    const service: Duplex =
      base.protocol === 'https:'
        ? connectSecurely(
            {
              host: base.hostname,
              port: Number(base.port),
              family: STACK_ADDRESS_FAMILY,
              servername: base.hostname,
              ca: developmentAuthority(),
              // A websocket is an HTTP/1.1 upgrade.
              ALPNProtocols: ['http/1.1'],
            },
            piped
          )
        : connect(
            {
              host: base.hostname,
              port: Number(base.port),
              family: STACK_ADDRESS_FAMILY,
            },
            piped
          );
    service.on('error', () => socket.destroy());
    socket.on('error', () => service.destroy());
    // Either side going away ends the other: a closed page must not leave
    // its connection to the service open.
    service.on('close', () => socket.destroy());
    socket.on('close', () => service.destroy());
  });

  const sockets = new Set<Duplex>();
  server.on('connection', (socket) => {
    sockets.add(socket);
    socket.on('close', () => sockets.delete(socket));
  });

  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;

  return {
    origin: `http://localhost:${port}`,
    unanswered,
    requests,
    syncStreams,
    stub: (stub) => {
      stubs.unshift(stub);
    },
    hold: (matches) => {
      const gate = { matches, waiting: [] as (() => void)[], released: false };
      holds.push(gate);
      return {
        held: () => gate.waiting.length,
        release: () => {
          gate.released = true;
          for (const resume of gate.waiting.splice(0)) resume();
        },
      };
    },
    close: () =>
      new Promise((resolve) => {
        for (const socket of sockets) socket.destroy();
        server.close(() => resolve());
      }),
  };
}
