/**
 * Macro's side of runtime 2: performs a page's requests. The page's SDK hands
 * each request to the frame document, which stamps whether the person had
 * just clicked or typed in the page and relays it here. This checks where it
 * goes (`routing.ts`), the viewer's consent, the gesture a change needs and
 * the rate, attaches the credential the page never sees, sends it without
 * cookies, and answers the page. Refusals reach the page as typed errors.
 */

import {
  type RouteContext,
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
  | { done: true }
);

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
};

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
    if (route.write && !gesture) {
      return refuseRequest(observe, id, 'gesture_required', route.kind);
    }
    if (!deps.admit(route.write)) {
      return refuseRequest(observe, id, 'rate_limited', route.kind);
    }
    if (route.kind === 'workspace' && !(await deps.consent())) {
      return refuseRequest(observe, id, 'consent_required', route.kind);
    }

    const body =
      message.body instanceof ArrayBuffer &&
      method !== 'GET' &&
      method !== 'HEAD'
        ? message.body
        : undefined;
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
      return refuseRequest(observe, id, 'unavailable', route.kind);
    }
    observe({
      kind: route.kind,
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
