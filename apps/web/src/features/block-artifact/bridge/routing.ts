/**
 * Where a page's request may go, decided in one place. The page's SDK sends
 * every request to a placeholder host per service (`<service>.sdk.invalid`);
 * this maps it to the real host or refuses it, and says whether it reads or
 * changes, whether it needs the viewer's consent, and where an own-database
 * write goes. See `docs/architecture/artifacts.md`, "The runtime".
 */

import postReads from './post-reads.json';

/** The suffix of the page SDK's placeholder hosts. */
export const SERVICE_HOST_SUFFIX = '.sdk.invalid';

/** The viewer's level on the artifact; "Can use" is `use`. */
export type ViewerLevel = 'view' | 'use' | 'edit' | 'owner';

/** SDK services a page may reach, and the app host each maps to. */
export type ServiceHosts = Readonly<Record<string, string>>;

export type RouteContext = {
  documentId: string;
  /** The viewer's level; `undefined` for a visitor on a public link. */
  level: ViewerLevel | undefined;
  /** The artifact's own database, when its version declares one. */
  ownDatabaseId: string | undefined;
  /** The connected apps the version calls as its viewer, by slug. */
  apps: ReadonlySet<string>;
  /** The base URL of each service a page may reach. */
  hosts: ServiceHosts;
};

/** What a request is, for the frame's checks. */
export type RequestKind =
  /** A shared read: no consent, and the only thing a visitor gets. */
  | 'shared'
  /** The artifact's own database: no consent. */
  | 'own'
  /** Other Macro data as the viewer: needs their consent. */
  | 'workspace'
  /**
   * The viewer's own connected apps: needs their consent to the app. The
   * server runs only tools the app marks read-only and refuses a write,
   * which the person then confirms in Macro.
   */
  | 'app';

export type RefusalCode =
  | 'not_allowed'
  | 'sign_in_required'
  | 'read_only'
  | 'app_not_declared';

export type Route =
  | {
      ok: true;
      kind: RequestKind;
      /** Whether it changes anything; a change needs a gesture. */
      write: boolean;
      /** The real URL to send to. */
      url: string;
      /** The SDK path, without the host. */
      path: string;
      /** The connected app a request of kind `app` names, if it names one. */
      app?: string;
    }
  | { ok: false; code: RefusalCode };

/**
 * Services a page never reaches. `unfurl` fetches any URL it is given, so
 * a page could carry what it read out in that URL; `connection` is the
 * websocket gateway, which requests over `fetch` never use.
 */
const REFUSED_SERVICES = new Set(['unfurl', 'connection']);

/** The requests the scope counts as reads though they are POSTs. */
const POST_READS: ReadonlyArray<readonly [string, string]> =
  postReads as unknown as ReadonlyArray<readonly [string, string]>;

function matches(template: string, path: string): boolean {
  const want = template.split('/');
  const have = path.split('/');
  if (want.length !== have.length) return false;
  return want.every(
    (segment, index) =>
      (segment.startsWith('{') &&
        segment.endsWith('}') &&
        have[index] !== '') ||
      segment === have[index]
  );
}

/** Whether `method` `path` only reads, as the credential's scope counts it. */
export function isRead(method: string, path: string): boolean {
  const upper = method.toUpperCase();
  if (upper === 'GET' || upper === 'HEAD' || upper === 'OPTIONS') return true;
  return POST_READS.some(
    ([readMethod, template]) => readMethod === upper && matches(template, path)
  );
}

/**
 * The runtime's own control routes: a page never calls them itself. Its
 * refreshes go through `macro.refresh`, which the frame performs.
 */
function isControlRoute(path: string): boolean {
  return /^\/artifacts\/(pins$|[^/]+\/((credential|consent|pin|view)$|refresh(\/|$)))/.test(
    path
  );
}

/** `/artifacts/{id}/refresh/{name}` for this artifact. */
export function refreshPath(documentId: string, name: string): string {
  return `/artifacts/${encodeURIComponent(documentId)}/refresh/${encodeURIComponent(name)}`;
}

/** `/artifacts/{id}/shared/{name}` for this artifact. */
export function sharedPath(documentId: string, name: string): string {
  return `/artifacts/${encodeURIComponent(documentId)}/shared/${encodeURIComponent(name)}`;
}

/**
 * `/artifacts/{id}/public/shared/{name}`: a shared read for a visitor, who
 * proves the public link let them in with its content token in the body.
 */
export function visitorSharedPath(documentId: string, name: string): string {
  return `/artifacts/${encodeURIComponent(documentId)}/public/shared/${encodeURIComponent(name)}`;
}

/**
 * Whether `path` is the stored answer of one of this artifact's shared reads:
 * exactly `/artifacts/{id}/shared/{name}`. Anything below a name (the owner's
 * preview of what approving would share) is not, so it never skips consent.
 */
function isSharedReadPath(path: string, context: RouteContext): boolean {
  const prefix = `/artifacts/${encodeURIComponent(context.documentId)}/shared/`;
  if (!path.startsWith(prefix)) return false;
  const name = path.slice(prefix.length);
  return name !== '' && !name.includes('/');
}

/** Where a "Can use" viewer's own-database write goes. */
export function ownDatabaseOpsPath(documentId: string): string {
  return `/artifacts/${encodeURIComponent(documentId)}/database/ops`;
}

/**
 * The page's URL, its SDK service and that service's real host, when it is
 * a placeholder for a service a page may reach; `undefined` otherwise.
 */
function serviceTarget(
  rawUrl: string,
  hosts: ServiceHosts
): { url: URL; service: string; host: string } | undefined {
  let url: URL;
  try {
    url = new URL(rawUrl);
  } catch {
    return undefined;
  }
  const plain =
    url.protocol === 'https:' &&
    url.port === '' &&
    url.username === '' &&
    url.password === '';
  if (!plain || !url.hostname.endsWith(SERVICE_HOST_SUFFIX)) return undefined;
  const service = url.hostname.slice(0, -SERVICE_HOST_SUFFIX.length);
  const host = hosts[service];
  if (REFUSED_SERVICES.has(service) || host === undefined) return undefined;
  if (isControlRoute(url.pathname)) return undefined;
  return { url, service, host };
}

/**
 * The viewer's own connected apps: `/connected-apps`, and one app's tools
 * and calls. `app` is the slug the path names, if any.
 */
const OWN_APP_PATH = /^\/connected-apps(?:\/([^/]+)\/(tools|calls))?$/;

/**
 * A request for the viewer's own connected apps, or `undefined` when `path`
 * is not one. The server tells a read from a write by the app's own marks,
 * so the frame sends every call as a read; a refused write comes back to be
 * confirmed by the person.
 */
function routeOwnApp(
  host: string,
  path: string,
  context: RouteContext
): Route | undefined {
  const ownApp = OWN_APP_PATH.exec(path);
  if (!ownApp) return undefined;
  const app =
    ownApp[1] === undefined ? undefined : decodeURIComponent(ownApp[1]);
  if (app !== undefined && !context.apps.has(app)) {
    return { ok: false, code: 'app_not_declared' };
  }
  return {
    ok: true,
    kind: 'app',
    write: false,
    url: `${host}${path}`,
    path,
    app,
  };
}

/** Decide where `method` `rawUrl` from the page may go. */
export function routeRequest(
  method: string,
  rawUrl: string,
  context: RouteContext
): Route {
  const target = serviceTarget(rawUrl, context.hosts);
  if (!target) return { ok: false, code: 'not_allowed' };
  const { url, service, host } = target;
  const path = url.pathname;

  const write = !isRead(method, path);
  const send = (kind: RequestKind, sendPath = path) =>
    ({
      ok: true,
      kind,
      write,
      url: `${host}${sendPath}${url.search}`,
      path,
    }) as const;

  if (service === 'storage' && !write && isSharedReadPath(path, context)) {
    return send('shared');
  }
  if (context.level === undefined) {
    return { ok: false, code: 'sign_in_required' };
  }

  const ownApp =
    service === 'agent-harness' ? routeOwnApp(host, path, context) : undefined;
  if (ownApp) return ownApp;

  if (write && context.level === 'view') {
    return { ok: false, code: 'read_only' };
  }

  const own = context.ownDatabaseId
    ? `/databases/${context.ownDatabaseId}`
    : undefined;
  if (
    service === 'storage' &&
    own &&
    (path === own || path.startsWith(`${own}/`))
  ) {
    // "Can use" changes rows through the artifact, which accepts the same
    // batch the database does; Edit and Owner reach the database itself.
    if (
      context.level === 'use' &&
      method.toUpperCase() === 'POST' &&
      path === `${own}/ops`
    ) {
      return send('own', ownDatabaseOpsPath(context.documentId));
    }
    return send('own');
  }
  return send('workspace');
}

/** The SDK service each app host serves, from the app's own host table. */
export function serviceHosts(
  servers: Readonly<Record<string, string>>
): ServiceHosts {
  const storage = servers['document-storage-service'];
  const pairs: Array<[string, string | undefined]> = [
    ['agent-harness', servers['agent-harness']],
    ['storage', storage],
    ['properties', storage],
    ['search', storage],
    ['auth', servers['auth-service']],
    ['email', servers['email-service']],
    ['calendar', servers['calendar-service']],
    ['cognition', servers['cognition-service']],
    ['notification', servers['notification-service']],
    ['scheduled-action', servers['scheduled-action']],
    ['static-files', servers['static-file']],
    ['contacts', servers.contacts],
  ];
  return Object.fromEntries(
    pairs.filter((pair): pair is [string, string] => pair[1] !== undefined)
  );
}

/** Kinds of item a refused path can name, for Request access. */
const ENTITY_PATHS: ReadonlyArray<readonly [RegExp, string]> = [
  [/^\/documents\/([0-9a-f-]{36})(?:\/|$)/, 'document'],
  [/^\/projects\/([0-9a-f-]{36})(?:\/|$)/, 'project'],
  [/^\/chats\/([0-9a-f-]{36})(?:\/|$)/, 'chat'],
  [/^\/databases\/([0-9a-f-]{36})(?:\/|$)/, 'database'],
  [/^\/initiatives\/([0-9a-f-]{36})(?:\/|$)/, 'initiative'],
];

/** The item a refused request names, when its path names one. */
export function refusedEntity(
  path: string
): { type: string; id: string } | undefined {
  for (const [pattern, type] of ENTITY_PATHS) {
    const id = pattern.exec(path)?.[1];
    if (id) return { type, id };
  }
  return undefined;
}
