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
  | 'app_not_declared'
  | 'app_not_connected'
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

/** A page's write to a connected app, as Macro asks the person to confirm it. */
export type AppWrite = {
  /** The app's slug. */
  app: string;
  /** The tool's name on the app. */
  tool: string;
  /** The arguments the page chose. */
  arguments: Record<string, unknown>;
  /** What the app says the tool does, when it says. */
  description?: string;
};

export type BridgeDeps = {
  documentId: string;
  /** The viewer's level; `undefined` for a visitor, who gets no credential. */
  level: () => ViewerLevel | undefined;
  ownDatabaseId: () => string | undefined;
  /** The connected apps the version calls as its viewer, by slug. */
  apps: () => ReadonlySet<string>;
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
  /**
   * Whether the viewer lets the page act as them, and use `app` of theirs
   * when one is named; asks when they have not.
   */
  consent: (app?: string) => Promise<boolean>;
  /** Ask the person, in Macro's dialog, to connect `app`; `true` once connected. */
  connectApp: (app: string) => Promise<boolean>;
  /** Show the person a page's write in Macro's dialog; `true` to make it. */
  confirmAppWrite: (write: AppWrite) => Promise<boolean>;
  /**
   * Make a write the person confirmed, with their own session in Macro,
   * never the page's credential. Answers the tool's result; throws when
   * the call could not be made.
   */
  writeAsPerson: (write: AppWrite) => Promise<unknown>;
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
  app_not_declared: 403,
  app_not_connected: 409,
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

/** Text the page's SDK sent as a request body. */
function bodyText(body: ArrayBuffer | undefined): string {
  return body ? new TextDecoder().decode(body) : '';
}

/** The tool and arguments of a call's body, when it is one. */
function appCall(
  body: ArrayBuffer | undefined
): Pick<AppWrite, 'tool' | 'arguments'> | undefined {
  let parsed: unknown;
  try {
    parsed = JSON.parse(bodyText(body));
  } catch {
    return undefined;
  }
  if (!isRecord(parsed) || typeof parsed.tool !== 'string') return undefined;
  const args = parsed.arguments ?? {};
  if (!isRecord(args) || Array.isArray(args)) return undefined;
  return { tool: parsed.tool, arguments: args };
}

/** The refusal `code` a JSON error body carries, if any. */
function errorCode(body: unknown): unknown {
  return isRecord(body) ? body.code : undefined;
}

/** The method a page's request names, GET when it names none. */
function requestMethod(message: PageRequestMessage): string {
  return typeof message.method === 'string' ? message.method : 'GET';
}

/** A 200 answer carrying `value` as JSON. */
function jsonAnswer(id: number, value: unknown): Answer {
  return {
    type: 'macro:answer',
    id,
    status: 200,
    statusText: '',
    headers: [['content-type', 'application/json']],
    body: encoder.encode(JSON.stringify(value)).buffer as ArrayBuffer,
  };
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
    const method = requestMethod(message);
    if (typeof message.url !== 'string')
      return refuseRequest(observe, id, 'not_allowed');
    const context: RouteContext = {
      documentId: deps.documentId,
      level: deps.level(),
      ownDatabaseId: deps.ownDatabaseId(),
      apps: deps.apps(),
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
    if (route.kind === 'app') {
      return await appRequest(route, method, message, gesture, observe);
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

  /** An answer with `response`'s status, kept headers and body. */
  const forward = async (id: number, response: Response): Promise<Answer> => ({
    type: 'macro:answer',
    id,
    status: response.status,
    statusText: response.statusText,
    headers: headerPairs([...response.headers.entries()], RESPONSE_HEADERS),
    body: await response.arrayBuffer(),
  });

  /** What the app says `tool` does, read with the page's credential. */
  const toolDescription = async (
    app: string,
    tool: string
  ): Promise<string | undefined> => {
    const host = deps.hosts['agent-harness'];
    if (!host) return undefined;
    try {
      const response = await send(
        `${host}/connected-apps/${encodeURIComponent(app)}/tools`,
        { method: 'GET', headers: [['accept', 'application/json']] },
        true
      );
      const tools = response.ok ? await readJson(response) : undefined;
      const found = Array.isArray(tools)
        ? tools.find((entry) => isRecord(entry) && entry.name === tool)
        : undefined;
      return isRecord(found) && typeof found.description === 'string'
        ? found.description
        : undefined;
    } catch {
      return undefined;
    }
  };

  /** The page's own-app request sent, with the person asked to connect the
   * app once when they have not; the response and its JSON error body. */
  const sendConnecting = async (
    route: Extract<ReturnType<typeof routeRequest>, { ok: true }>,
    init: RequestInit
  ): Promise<{ response: Response; body: unknown } | RefusalCode> => {
    const sendOnce = async () => {
      const response = await send(route.url, init, true);
      const body = response.ok ? undefined : await readJson(response.clone());
      return { response, body };
    };
    const first = await sendOnce();
    if (errorCode(first.body) !== 'app_not_connected') return first;
    if (route.app === undefined || !(await deps.connectApp(route.app))) {
      return 'app_not_connected';
    }
    return await sendOnce();
  };

  /**
   * A write the server refused the page: shown to the person, after a click
   * in the page, and made with their own session only when they confirm it.
   */
  const confirmedWrite = async (
    id: number,
    app: string | undefined,
    body: ArrayBuffer | undefined,
    gesture: boolean,
    refused: (code: RefusalCode) => Answer,
    observe: Observe
  ): Promise<Answer> => {
    const call = appCall(body);
    if (app === undefined || call === undefined) return refused('not_allowed');
    if (!gesture) return refused('gesture_required');
    if (!deps.admit(true)) return refused('rate_limited');
    const write: AppWrite = {
      app,
      ...call,
      description: await toolDescription(app, call.tool),
    };
    if (!(await deps.confirmAppWrite(write))) return refused('cancelled');
    let result: unknown;
    try {
      result = await deps.writeAsPerson(write);
    } catch {
      return refused('unavailable');
    }
    observe({ kind: 'app', write: true, status: 200 });
    return jsonAnswer(id, result);
  };

  /**
   * A request for the viewer's own connected apps. An app they have not
   * connected is put to them to connect, then sent once more; a write goes to
   * the person to confirm; and the page learns only which of the apps it
   * names are connected, never what else the person has connected.
   */
  const appRequest = async (
    route: Extract<ReturnType<typeof routeRequest>, { ok: true }>,
    method: string,
    message: PageRequestMessage,
    gesture: boolean,
    observe: Observe
  ): Promise<Answer> => {
    const { id } = message;
    const refused = (code: RefusalCode) => {
      observe({ kind: 'app', write: false, status: code });
      return refusalResponse(id, REFUSAL_STATUS[code], refuse(code));
    };
    if (!(await deps.consent(route.app))) return refused('consent_required');
    const body =
      message.body instanceof ArrayBuffer && method === 'POST'
        ? message.body
        : undefined;

    let sent: Awaited<ReturnType<typeof sendConnecting>>;
    try {
      sent = await sendConnecting(route, {
        method,
        headers: headerPairs(message.headers, REQUEST_HEADERS),
        body,
      });
    } catch {
      return refused('unavailable');
    }
    if (typeof sent === 'string') return refused(sent);

    const code = errorCode(sent.body);
    if (code === 'app_not_connected') return refused('app_not_connected');
    if (code === 'read_only') return refused('read_only');
    if (code === 'confirmation_required') {
      return await confirmedWrite(
        id,
        route.app,
        body,
        gesture,
        refused,
        observe
      );
    }
    observe({ kind: 'app', write: false, status: sent.response.status });
    if (route.app === undefined && sent.response.ok) {
      const listed = await readJson(sent.response);
      const apps = deps.apps();
      const named = Array.isArray(listed)
        ? listed.filter(
            (app) =>
              isRecord(app) && typeof app.key === 'string' && apps.has(app.key)
          )
        : [];
      return jsonAnswer(id, named);
    }
    return await forward(id, sent.response);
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

  /**
   * Ask the viewer to connect one of the apps the version names, after a
   * click in the page and their consent to the page using it.
   */
  const connectApp = async (
    message: PageRequestMessage,
    gesture: boolean
  ): Promise<Answer> => {
    const { id } = message;
    const answer = (code: RefusalCode): Answer => ({
      type: 'macro:answer',
      id,
      refusal: refuse(code),
    });
    const app = message.app;
    if (typeof app !== 'string' || !deps.apps().has(app)) {
      return answer('app_not_declared');
    }
    if (deps.level() === undefined) return answer('sign_in_required');
    if (!gesture) return answer('gesture_required');
    if (!(await deps.consent(app))) return answer('consent_required');
    return (await deps.connectApp(app))
      ? { type: 'macro:answer', id, done: true }
      : answer('cancelled');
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
        case 'macro:connectApp':
          return await connectApp(typed, gesture);
        default:
          return undefined;
      }
    },
  };
}

export type Bridge = ReturnType<typeof createBridge>;
