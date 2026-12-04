/**
 * Macro's side of runtime 2: performs a page's requests. The page's SDK hands
 * each request to the frame document, which stamps whether the person had
 * just clicked or typed in the page and relays it here. This checks where it
 * goes (`routing.ts`), the viewer's consent, the gesture a change needs and
 * the rate, attaches the credential the page never sees, sends it without
 * cookies, and answers the page. Refusals reach the page as typed errors.
 */

import {
  type RequestKind,
  type Route,
  type RouteContext,
  refreshPath,
  refusedEntity,
  routeRequest,
  type ServiceHosts,
  sharedPath,
  type ViewerLevel,
  visitorSharedPath,
} from './routing';

/** Why a request was refused, as the page's `macro.refusal(error)` reads it. */
export type RefusalCode =
  | 'consent_required'
  | 'gesture_required'
  | 'read_only'
  | 'no_access'
  | 'rate_limited'
  | 'not_allowed'
  | 'sign_in_required'
  | 'waiting_for_approval'
  | 'not_shared'
  | 'not_declared'
  | 'paused'
  | 'routine_changed'
  | 'routine_unavailable'
  | 'allowance_exhausted'
  | 'apps_not_connected'
  | 'cancelled'
  | 'unavailable';

export type RefusedEntity = { type: string; id: string };

export type Refusal = {
  code: RefusalCode;
  message: string;
  entity?: RefusedEntity;
};

/** A message the page sends, as the frame relays it. */
export type PageRequestMessage = {
  type: string;
  id: number;
  [key: string]: unknown;
};

/** What goes back to the page for one request id. */
export type Answer = { type: 'macro:answer'; id: number } & (
  | {
      status: number;
      statusText: string;
      headers: Array<[string, string]>;
      body: ArrayBuffer | null;
    }
  | { refusal: Refusal }
  | { shared: unknown }
  | { refresh: RefreshAnswer }
  | { done: true }
);

/** What a page's refresh did, once any run it waited for ended. */
export type RefreshAnswer = {
  outcome: 'fresh' | 'started' | 'running';
  lastRunAt: string | null;
  finished: boolean;
};

/** A request's outcome, for its span. */
export type Outcome = {
  kind: string;
  write: boolean;
  status: number | RefusalCode;
};

export type Observe = (outcome: Outcome) => void;

export type BridgeDeps = {
  documentId: string;
  /** The viewer's level; `undefined` for a visitor, who gets no credential. */
  level: () => ViewerLevel | undefined;
  ownDatabaseId: () => string | undefined;
  hosts: ServiceHosts;
  /** The current credential, renewed before it expires. */
  credential: () => Promise<string>;
  /**
   * A visitor's content token from the public link, which the visitor route
   * for shared reads checks; `undefined` until the frame has one.
   */
  visitorToken: () => string | undefined;
  /** A new credential, after a 401. */
  renewCredential: () => Promise<string>;
  /** Whether the viewer lets the page act as them; asks when they have not. */
  consent: () => Promise<boolean>;
  /**
   * Whether to refuse a request to the artifact's own database at `path`
   * before it is sent; none is refused when unset. A render holding the
   * owner's credential allows only the reads every reader can make.
   */
  refuseOwnPath?: (path: string) => boolean;
  /**
   * The body to send, without consent, in place of the page's for a request
   * that would otherwise need it, when that request reads only the
   * artifact's own database; `undefined` leaves it a workspace request.
   * Unset, every such request needs consent. A render, which never has
   * consent, sends the page's own-database SQL reads held to that database.
   */
  ownWorkspaceRead?: (
    method: string,
    path: string,
    body: unknown
  ) => ArrayBuffer | undefined;
  /** Take one request from the artifact's allowance. */
  admit: (write: boolean) => boolean;
  /** The words for a refusal. */
  describe: (code: RefusalCode, entity?: RefusedEntity) => string;
  /** Show the destination in Macro's dialog; `true` to open it. */
  confirmOpenUrl: (url: string) => Promise<boolean>;
  openUrl: (url: string) => void;
  /** Ask, in Macro's dialog, whether to request access; `true` once sent. */
  requestAccess: (entity: RefusedEntity) => Promise<boolean>;
  fetch: typeof fetch;
  /** Wait before asking again whether a run ended; a timer by default. */
  sleep?: (ms: number) => Promise<void>;
};

/** How often, and how long, the frame asks whether a refresh's run ended. */
const REFRESH_POLL_MS = 2_000;
const REFRESH_WAIT_MS = 180_000;

const REFRESH_REFUSALS = new Set<RefusalCode>([
  'waiting_for_approval',
  'not_declared',
  'paused',
  'routine_changed',
  'routine_unavailable',
  'allowance_exhausted',
  'apps_not_connected',
  'unavailable',
]);

function isRefreshRefusal(code: unknown): code is RefusalCode {
  return typeof code === 'string' && REFRESH_REFUSALS.has(code as RefusalCode);
}

const REQUEST_HEADERS = new Set([
  'accept',
  'content-type',
  'if-match',
  'if-none-match',
]);

const RESPONSE_HEADERS = new Set([
  'content-type',
  'etag',
  'last-modified',
  'retry-after',
]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

const encoder = new TextEncoder();

/** A refusal as an HTTP answer, so the page's SDK raises its usual error. */
function refusalResponse(
  id: number,
  status: number,
  refusal: Refusal,
  extra: Record<string, unknown> = {}
): Answer {
  const body = encoder.encode(
    JSON.stringify({ ...extra, message: refusal.message, refusal })
  );
  return {
    type: 'macro:answer',
    id,
    status,
    statusText: '',
    headers: [['content-type', 'application/json']],
    body: body.buffer as ArrayBuffer,
  };
}

const REFUSAL_STATUS: Record<RefusalCode, number> = {
  consent_required: 403,
  gesture_required: 403,
  read_only: 403,
  no_access: 403,
  rate_limited: 429,
  not_allowed: 403,
  sign_in_required: 401,
  waiting_for_approval: 409,
  not_shared: 404,
  not_declared: 404,
  paused: 409,
  routine_changed: 409,
  routine_unavailable: 409,
  allowance_exhausted: 409,
  apps_not_connected: 409,
  cancelled: 409,
  unavailable: 503,
};

function headerPairs(
  headers: unknown,
  allowed: Set<string>
): Array<[string, string]> {
  if (!Array.isArray(headers)) return [];
  return headers.filter(
    (pair): pair is [string, string] =>
      Array.isArray(pair) &&
      typeof pair[0] === 'string' &&
      typeof pair[1] === 'string' &&
      allowed.has(pair[0].toLowerCase())
  );
}

async function readJson(response: Response): Promise<unknown> {
  try {
    return await response.json();
  } catch {
    return undefined;
  }
}

/** The bridge for one surface. */
export function createBridge(deps: BridgeDeps) {
  const refuse = (code: RefusalCode, entity?: RefusedEntity): Refusal => ({
    code,
    message: deps.describe(code, entity),
    ...(entity ? { entity } : {}),
  });

  const refuseRequest = (
    observe: Observe,
    id: number,
    code: RefusalCode,
    kind = 'refused'
  ) => {
    observe({ kind, write: false, status: code });
    return refusalResponse(id, REFUSAL_STATUS[code], refuse(code));
  };

  /** Send with the credential, without cookies; renew once on a 401. */
  const send = async (url: string, init: RequestInit, signed: boolean) => {
    const attempt = async (token: string | undefined) => {
      const headers = new Headers(init.headers);
      if (token) headers.set('authorization', `Bearer ${token}`);
      return await deps.fetch(url, {
        ...init,
        headers,
        credentials: 'omit',
        mode: 'cors',
        redirect: 'error',
        referrerPolicy: 'no-referrer',
      });
    };
    if (!signed) return await attempt(undefined);
    const response = await attempt(await deps.credential());
    if (response.status !== 401) return response;
    return await attempt(await deps.renewCredential());
  };

  /** A shared read for a visitor, who holds no credential. */
  const visitorShared = async (name: string): Promise<Response> => {
    const host = deps.hosts.storage;
    const token = deps.visitorToken();
    if (!host || !token) {
      return new Response(null, { status: 401 });
    }
    return await send(
      `${host}${visitorSharedPath(deps.documentId, name)}`,
      {
        method: 'POST',
        headers: [
          ['accept', 'application/json'],
          ['content-type', 'application/json'],
        ],
        body: JSON.stringify({ token }),
      },
      false
    );
  };

  /**
   * The request's kind and the body to send: a workspace read the host holds
   * to the own database (`ownWorkspaceRead`, storage only) goes as an own read, with the
   * host's body; any other keeps the page's body, which a GET or HEAD has none of.
   */
  const hostRead = (
    route: Extract<Route, { ok: true }>,
    method: string,
    pageBody: unknown
  ): { kind: RequestKind; body: ArrayBuffer | undefined } => {
    // Only the storage service holds the own database: the same path on
    // another service is no own read, whatever its body says.
    const storage = deps.hosts.storage;
    const toStorage =
      storage !== undefined && route.url.startsWith(`${storage}/`);
    const held =
      route.kind === 'workspace' && toStorage
        ? deps.ownWorkspaceRead?.(method, route.path, pageBody)
        : undefined;
    if (held) return { kind: 'own', body: held };
    const sendsBody =
      pageBody instanceof ArrayBuffer && method !== 'GET' && method !== 'HEAD';
    return { kind: route.kind, body: sendsBody ? pageBody : undefined };
  };

  const request = async (
    message: PageRequestMessage,
    gesture: boolean,
    observe: Observe
  ): Promise<Answer> => {
    const { id } = message;
    const method = typeof message.method === 'string' ? message.method : 'GET';
    if (typeof message.url !== 'string')
      return refuseRequest(observe, id, 'not_allowed');
    const context: RouteContext = {
      documentId: deps.documentId,
      level: deps.level(),
      ownDatabaseId: deps.ownDatabaseId(),
      hosts: deps.hosts,
    };
    const route = routeRequest(method, message.url, context);
    if (!route.ok) return refuseRequest(observe, id, route.code);
    if (route.kind === 'own' && deps.refuseOwnPath?.(route.path)) {
      return refuseRequest(observe, id, 'not_allowed', route.kind);
    }
    if (route.write && !gesture) {
      return refuseRequest(observe, id, 'gesture_required', route.kind);
    }
    if (!deps.admit(route.write)) {
      return refuseRequest(observe, id, 'rate_limited', route.kind);
    }
    const { kind, body } = hostRead(route, method, message.body);
    if (kind === 'workspace' && !(await deps.consent())) {
      return refuseRequest(observe, id, 'consent_required', kind);
    }

    let response: Response;
    try {
      // A visitor's shared read goes to the visitor route with their token.
      const sharedName =
        route.kind === 'shared' && context.level === undefined
          ? decodeURIComponent(route.path.split('/').pop() ?? '')
          : undefined;
      response =
        sharedName !== undefined
          ? await visitorShared(sharedName)
          : await send(
              route.url,
              {
                method,
                headers: headerPairs(message.headers, REQUEST_HEADERS),
                body,
              },
              context.level !== undefined
            );
    } catch {
      return refuseRequest(observe, id, 'unavailable', kind);
    }
    observe({
      kind,
      write: route.write,
      status: response.status,
    });

    const entity =
      response.status === 403 ? refusedEntity(route.path) : undefined;
    if (entity) {
      const original = await readJson(response);
      return refusalResponse(
        id,
        403,
        refuse('no_access', entity),
        isRecord(original) ? original : {}
      );
    }
    return {
      type: 'macro:answer',
      id,
      status: response.status,
      statusText: response.statusText,
      headers: headerPairs([...response.headers.entries()], RESPONSE_HEADERS),
      body: await response.arrayBuffer(),
    };
  };

  const shared = async (message: PageRequestMessage): Promise<Answer> => {
    const { id } = message;
    const answer = (refusal: Refusal): Answer => ({
      type: 'macro:answer',
      id,
      refusal,
    });
    if (typeof message.name !== 'string' || message.name === '') {
      return answer(refuse('not_shared'));
    }
    if (!deps.admit(false)) return answer(refuse('rate_limited'));
    const host = deps.hosts.storage;
    if (!host) return answer(refuse('unavailable'));
    let response: Response;
    try {
      response =
        deps.level() === undefined
          ? await visitorShared(message.name)
          : await send(
              `${host}${sharedPath(deps.documentId, message.name)}`,
              { method: 'GET', headers: [['accept', 'application/json']] },
              true
            );
    } catch {
      return answer(refuse('unavailable'));
    }
    const body = await readJson(response);
    if (response.ok && isRecord(body)) {
      return { type: 'macro:answer', id, shared: body };
    }
    const code = isRecord(body) ? body.code : undefined;
    if (code === 'waiting_for_approval') {
      return answer(refuse('waiting_for_approval'));
    }
    if (code === 'not_shared' || response.status === 404) {
      return answer(refuse('not_shared'));
    }
    if (response.status === 401 || response.status === 403) {
      return answer(refuse('no_access'));
    }
    return answer(refuse('unavailable'));
  };

  const sleep =
    deps.sleep ??
    ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));

  /**
   * Ask for a refresh's routine to run now, then wait for the run to end. The
   * page passes only the name; nothing runs for a visitor, and nothing acts
   * as the viewer, so it needs neither consent nor a gesture.
   */
  const refresh = async (message: PageRequestMessage): Promise<Answer> => {
    const { id } = message;
    const answer = (refusal: Refusal): Answer => ({
      type: 'macro:answer',
      id,
      refusal,
    });
    const name = message.name;
    if (typeof name !== 'string' || name === '') {
      return answer(refuse('not_declared'));
    }
    if (deps.level() === undefined) return answer(refuse('sign_in_required'));
    if (!deps.admit(false)) return answer(refuse('rate_limited'));
    const host = deps.hosts.storage;
    if (!host) return answer(refuse('unavailable'));
    const url = `${host}${refreshPath(deps.documentId, name)}`;
    const refused = (response: Response, body: unknown): Answer => {
      const code = isRecord(body) ? body.code : undefined;
      if (isRefreshRefusal(code)) return answer(refuse(code));
      if (response.status === 404) return answer(refuse('not_declared'));
      if (response.status === 429) return answer(refuse('rate_limited'));
      if (response.status === 401 || response.status === 403) {
        return answer(refuse('no_access'));
      }
      return answer(refuse('unavailable'));
    };

    let response: Response;
    try {
      response = await send(
        url,
        { method: 'POST', headers: [['accept', 'application/json']] },
        true
      );
    } catch {
      return answer(refuse('unavailable'));
    }
    const body = await readJson(response);
    if (!response.ok || !isRecord(body)) return refused(response, body);
    const outcome = body.outcome;
    if (outcome !== 'fresh' && outcome !== 'started' && outcome !== 'running') {
      return answer(refuse('unavailable'));
    }
    const lastRunAt =
      typeof body.lastRunAt === 'string' ? body.lastRunAt : null;
    if (outcome === 'fresh') {
      return {
        type: 'macro:answer',
        id,
        refresh: { outcome, lastRunAt, finished: true },
      };
    }

    // Wait for the run, asking where it stands; a run started here has no
    // start time yet, so it ends once none is in progress.
    let latest = lastRunAt;
    for (let waited = 0; waited < REFRESH_WAIT_MS; waited += REFRESH_POLL_MS) {
      await sleep(REFRESH_POLL_MS);
      let status: Response;
      try {
        status = await send(
          url,
          { method: 'GET', headers: [['accept', 'application/json']] },
          true
        );
      } catch {
        continue;
      }
      const state = await readJson(status);
      if (!status.ok || !isRecord(state)) return refused(status, state);
      if (typeof state.lastRunAt === 'string') latest = state.lastRunAt;
      if (state.running !== true) {
        return {
          type: 'macro:answer',
          id,
          refresh: { outcome, lastRunAt: latest, finished: true },
        };
      }
    }
    return {
      type: 'macro:answer',
      id,
      refresh: { outcome, lastRunAt: latest, finished: false },
    };
  };

  const openUrl = async (message: PageRequestMessage): Promise<Answer> => {
    const { id } = message;
    let url: URL | undefined;
    try {
      url = typeof message.url === 'string' ? new URL(message.url) : undefined;
    } catch {
      url = undefined;
    }
    if (!url || (url.protocol !== 'https:' && url.protocol !== 'http:')) {
      return { type: 'macro:answer', id, refusal: refuse('not_allowed') };
    }
    if (!(await deps.confirmOpenUrl(url.href))) {
      return { type: 'macro:answer', id, refusal: refuse('cancelled') };
    }
    deps.openUrl(url.href);
    return { type: 'macro:answer', id, done: true };
  };

  const requestAccess = async (
    message: PageRequestMessage,
    gesture: boolean
  ): Promise<Answer> => {
    const { id } = message;
    const entity = message.entity;
    if (
      !isRecord(entity) ||
      typeof entity.type !== 'string' ||
      typeof entity.id !== 'string' ||
      deps.level() === undefined
    ) {
      return { type: 'macro:answer', id, refusal: refuse('not_allowed') };
    }
    if (!gesture) {
      return { type: 'macro:answer', id, refusal: refuse('gesture_required') };
    }
    const sent = await deps.requestAccess({ type: entity.type, id: entity.id });
    return sent
      ? { type: 'macro:answer', id, done: true }
      : { type: 'macro:answer', id, refusal: refuse('cancelled') };
  };

  return {
    /**
     * Answer one page message, or `undefined` when it is not a request.
     * `gesture` is the frame document's stamp, never the page's say-so.
     */
    async handle(
      message: unknown,
      gesture: boolean,
      observe: Observe = () => {}
    ): Promise<Answer | undefined> {
      if (
        !isRecord(message) ||
        typeof message.type !== 'string' ||
        typeof message.id !== 'number'
      ) {
        return undefined;
      }
      const typed = message as PageRequestMessage;
      switch (typed.type) {
        case 'macro:request':
          return await request(typed, gesture, observe);
        case 'macro:shared':
          return await shared(typed);
        case 'macro:refresh': {
          const answer = await refresh(typed);
          observe({
            kind: 'refresh',
            write: false,
            status: 'refusal' in answer ? answer.refusal.code : 200,
          });
          return answer;
        }
        case 'macro:openUrl':
          return await openUrl(typed);
        case 'macro:requestAccess':
          return await requestAccess(typed, gesture);
        default:
          return undefined;
      }
    },
  };
}

export type Bridge = ReturnType<typeof createBridge>;
