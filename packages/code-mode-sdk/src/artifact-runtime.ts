/**
 * Macro's artifact runtime, contract 2: the public SDK, built for a browser,
 * with a transport that hands every request to Macro's frame. The page holds
 * no credential and can reach nothing but its own origin; the frame checks
 * each request, attaches the viewer's credential and sends it.
 *
 * The serving edge puts this bundle ahead of every script in an artifact's
 * HTML (`/__macro/runtime/2.js`), so `window.macro` exists before page code
 * runs. Contract 1's members (`runtime`, `theme`, `onThemeChange`) keep their
 * meaning. See `docs/architecture/artifacts.md`, "The runtime".
 */

import type { ServiceName } from '../../sdk/src/config';
import { Macro } from '../../sdk/src/macro';

/** The contract this bundle implements. */
export const RUNTIME = '2';

/**
 * The page's client sends to these placeholder hosts, one per SDK service;
 * the frame maps each to the real host and refuses any other. A placeholder
 * resolves nowhere, so nothing reaches the network but through the frame.
 */
export const SERVICE_HOST_SUFFIX = '.sdk.invalid';

const SERVICES: readonly ServiceName[] = [
  'agent-harness',
  'storage',
  'auth',
  'email',
  'calendar',
  'cognition',
  'notification',
  'properties',
  'search',
  'scheduled-action',
  'static-files',
  'connection',
  'contacts',
  'unfurl',
];

/** The placeholder host for `service`. */
export function serviceHost(service: ServiceName): string {
  return `https://${service}${SERVICE_HOST_SUFFIX}`;
}

/** The viewer's level on the artifact. "Can use" is `use`. */
export type ViewerLevel = 'view' | 'use' | 'edit' | 'owner';

/** Who is looking at the page, as far as the page may know. */
export type Viewer = {
  /** `false` for a visitor on a public link: only shared reads work. */
  signedIn: boolean;
  /** Their level on the artifact. */
  level: ViewerLevel;
  /** Whether the page may change data as them ("Can use" and above). */
  canChange: boolean;
  /** Whether they let the page act as them in Macro. */
  consented: boolean;
};

/** Why the runtime or Macro refused a request. */
export type RefusalCode =
  /** The viewer has not let the page act as them. */
  | 'consent_required'
  /** A change was not started by a click or key press in the page. */
  | 'gesture_required'
  /** The viewer can only view the artifact, so the page only reads. */
  | 'read_only'
  /** The viewer cannot open what the request names. */
  | 'no_access'
  /** The page made too many requests. */
  | 'rate_limited'
  /** The request goes somewhere a page may not reach. */
  | 'not_allowed'
  /** A visitor on a public link: only shared reads work. */
  | 'sign_in_required'
  /** The shared read waits for its owner's approval. */
  | 'waiting_for_approval'
  /** The artifact shares no read by that name. */
  | 'not_shared'
  /** The artifact has no refresh by that name. */
  | 'not_declared'
  /** The refresh's routine is paused. */
  | 'paused'
  /** The refresh's routine changed and waits for its owner's approval again. */
  | 'routine_changed'
  /** The refresh's routine is gone or no longer its owner's. */
  | 'routine_unavailable'
  /** The routine's owner has no AI allowance left. */
  | 'allowance_exhausted'
  /** An app the routine uses is no longer connected for its owner. */
  | 'apps_not_connected'
  /** The page's version does not name that connected app. */
  | 'app_not_declared'
  /** The viewer has not connected the app, and did not connect it when asked. */
  | 'app_not_connected'
  /** The viewer declined, or Macro could not complete it. */
  | 'cancelled'
  /** Macro's frame did not answer. */
  | 'unavailable';

/** An item the viewer cannot open, so the page can offer Request access. */
export type RefusedEntity = { type: string; id: string };

/** A refusal, as the page shows it. */
export type Refusal = {
  code: RefusalCode;
  /** What to show the person, for example "You can't open this document". */
  message: string;
  /** The item they cannot open, for a 403 on one. */
  entity?: RefusedEntity;
};

/** A refusal from the runtime itself (shared reads, links, access requests). */
export class ArtifactRuntimeError extends Error {
  readonly code: RefusalCode;

  readonly entity?: RefusedEntity;

  constructor(refusal: Refusal) {
    super(refusal.message);
    this.name = 'ArtifactRuntimeError';
    this.code = refusal.code;
    this.entity = refusal.entity;
  }
}

/** A shared read's stored result. */
export type SharedRead<T = unknown> = {
  result: T;
  /** The person whose access the read runs with. */
  sharedBy: { name: string };
  refreshedAt: string;
  /** Rows kept as they were when it was approved. */
  frozen: boolean;
};

/** What asking for a refresh did, once any run it waited for ended. */
export type Refresh = {
  /**
   * `fresh`: the routine ran within its gap, so nothing started; `started`:
   * a run started; `running`: a run already in progress was waited for.
   */
  outcome: 'fresh' | 'started' | 'running';
  /** When the routine's latest run started, or `null` before its first. */
  lastRunAt: string | null;
  /** Whether that run ended before Macro stopped waiting for it. */
  finished: boolean;
};

/** One of the connected apps the page names, for the viewer looking. */
export type AppStatus = {
  /** The app's slug, as the version names it. */
  key: string;
  /** Its name, once the viewer has connected it; the slug until then. */
  name: string;
  /** Whether the viewer has connected it. */
  connected: boolean;
};

type Pending = {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
};

type Listener<T> = (value: T) => void;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function isRefusal(value: unknown): value is Refusal {
  return (
    isRecord(value) &&
    typeof value.code === 'string' &&
    typeof value.message === 'string'
  );
}

/**
 * The refusal behind `error`: one the runtime threw, or a refused SDK call
 * (whose error carries the frame's answer in `data.refusal`). `undefined`
 * for any other error.
 */
export function refusalOf(error: unknown): Refusal | undefined {
  if (error instanceof ArtifactRuntimeError) {
    return { code: error.code, message: error.message, entity: error.entity };
  }
  if (!isRecord(error) || !isRecord(error.data)) return undefined;
  const refusal = error.data.refusal;
  return isRefusal(refusal) ? refusal : undefined;
}

/** What the page's window gives the runtime. */
export type RuntimeWindow = Pick<
  Window,
  'addEventListener' | 'location' | 'history' | 'document'
> & {
  parent: Pick<Window, 'postMessage'>;
};

const TOKEN_PATH = /^\/t\/[^/]+\//;
const TOKEN = /^[A-Za-z0-9_.-]+$/;

/** Turn a request into what can cross `postMessage`. */
async function serializeRequest(request: Request) {
  const headers: Array<[string, string]> = [];
  request.headers.forEach((value, name) => {
    headers.push([name, value]);
  });
  const body =
    request.method === 'GET' || request.method === 'HEAD'
      ? null
      : await request.arrayBuffer();
  return {
    method: request.method,
    url: request.url,
    headers,
    body: body && body.byteLength > 0 ? body : null,
  };
}

const TOKEN_NAME = /^--[a-z][a-z0-9-]*$/;
/** A value that could end the rule or the style element, or escape out of it. */
const UNSAFE_VALUE = /[<>{};\\]/;
const MAX_TOKEN_VALUE = 512;

/**
 * Macro's cascade layers, declared first in the page: Macro's stylesheet's
 * defaults, the viewer's tokens, then its classes. Every rule the page writes
 * itself, layered or not, ranks above all three.
 */
const LAYERS = '@layer macro-defaults, macro-tokens, macro;';

/**
 * The style for the viewer's theme tokens (`--color-*`, `--font-*`) the app
 * resolved: one `:root` rule in the `macro-tokens` layer. Any name or value
 * that could break out of the rule is dropped.
 */
export function themeTokenRule(tokens: unknown): string | undefined {
  if (!isRecord(tokens)) return undefined;
  const declarations = Object.entries(tokens).flatMap(([name, value]) =>
    TOKEN_NAME.test(name) &&
    typeof value === 'string' &&
    value.length <= MAX_TOKEN_VALUE &&
    !UNSAFE_VALUE.test(value)
      ? [`${name}:${value}`]
      : []
  );
  return `${LAYERS}@layer macro-tokens{:root{${declarations.join(';')}}}`;
}

/**
 * Install `window.macro`: the SDK client over the frame's transport, plus
 * the runtime's own members. Returns the object installed.
 */
export function installArtifactRuntime(win: RuntimeWindow) {
  let nextId = 1;
  const pending = new Map<number, Pending>();
  const themeListeners = new Set<Listener<'light' | 'dark'>>();
  const viewerListeners = new Set<Listener<Viewer>>();
  const propsListeners = new Set<Listener<Record<string, unknown>>>();
  const initialTheme = new URLSearchParams(win.location.search).get('theme');
  let theme: 'light' | 'dark' = initialTheme === 'dark' ? 'dark' : 'light';
  let viewer: Viewer = {
    signedIn: false,
    level: 'view',
    canChange: false,
    consented: false,
  };
  let props: Record<string, unknown> = Object.freeze({});
  let declaredApps: readonly string[] = Object.freeze([]);
  let markReady: () => void = () => {};
  const ready = new Promise<void>((resolve) => {
    markReady = resolve;
  });

  const post = (message: Record<string, unknown>) =>
    win.parent.postMessage(message, '*');

  // Ask the frame and wait for its answer to this request id.
  const ask = (type: string, payload: Record<string, unknown>) =>
    new Promise<unknown>((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      post({ type, id, ...payload });
    });

  // The viewer's tokens go in a style element first in <head>, which also
  // declares Macro's layer order before anything the page declares.
  let tokenStyle: HTMLStyleElement | undefined;
  const applyTokens = (tokens: unknown) => {
    const rule = themeTokenRule(tokens);
    if (rule === undefined) return;
    if (!tokenStyle) {
      tokenStyle = win.document.createElement('style');
      tokenStyle.setAttribute('data-macro-tokens', '');
      const parent = win.document.head ?? win.document.documentElement;
      parent.insertBefore(tokenStyle, parent.firstChild);
    }
    tokenStyle.textContent = rule;
  };

  const applyTheme = (next: 'light' | 'dark') => {
    theme = next;
    win.document.documentElement.dataset.macroTheme = next;
    win.document.documentElement.style.colorScheme = next;
    for (const listener of themeListeners) listener(next);
  };

  // The content token rides in the page's path; a renewed one rewrites the
  // document URL in place so relative URLs carry it, with no reload.
  const renewToken = (token: unknown) => {
    if (typeof token !== 'string' || !TOKEN.test(token)) return;
    if (!TOKEN_PATH.test(win.location.pathname)) return;
    const path = win.location.pathname.replace(TOKEN_PATH, `/t/${token}/`);
    win.history.replaceState(
      win.history.state,
      '',
      path + win.location.search + win.location.hash
    );
  };

  const settle = (data: Record<string, unknown>) => {
    const id = typeof data.id === 'number' ? data.id : undefined;
    const waiting = id === undefined ? undefined : pending.get(id);
    if (id === undefined || !waiting) return;
    pending.delete(id);
    if (isRefusal(data.refusal)) {
      waiting.reject(new ArtifactRuntimeError(data.refusal));
      return;
    }
    waiting.resolve(data);
  };

  win.addEventListener('message', (event: MessageEvent) => {
    if (event.source !== win.parent) return;
    const data = event.data;
    if (!isRecord(data) || typeof data.type !== 'string') return;
    switch (data.type) {
      case 'macro:token':
        renewToken(data.token);
        return;
      case 'macro:theme':
        if (data.theme === 'light' || data.theme === 'dark') {
          applyTheme(data.theme);
          applyTokens(data.tokens);
        }
        return;
      case 'macro:init':
        if (isRecord(data.viewer)) {
          viewer = Object.freeze({ ...(data.viewer as Viewer) });
          for (const listener of viewerListeners) listener(viewer);
        }
        if (isRecord(data.props)) {
          props = Object.freeze({ ...data.props });
          for (const listener of propsListeners) listener(props);
        }
        if (Array.isArray(data.apps)) {
          declaredApps = Object.freeze(
            data.apps.filter((app): app is string => typeof app === 'string')
          );
        }
        markReady();
        return;
      case 'macro:answer':
        settle(data);
        return;
    }
  });

  /** The transport: each request goes to the frame, never the network. */
  const transport = async (
    input: RequestInfo | URL,
    init?: RequestInit
  ): Promise<Response> => {
    const request = new Request(input, init);
    const message = await serializeRequest(request);
    await ready;
    const answer = (await ask('macro:request', message)) as {
      status: number;
      statusText?: string;
      headers?: Array<[string, string]>;
      body?: ArrayBuffer | null;
    };
    // A null-body status takes no body, whatever the frame sent.
    const nullBody = [101, 204, 205, 304].includes(answer.status);
    return new Response(nullBody ? null : (answer.body ?? null), {
      status: answer.status,
      statusText: answer.statusText ?? '',
      headers: answer.headers ?? [],
    });
  };

  const hosts = Object.fromEntries(
    SERVICES.map((service) => [service, serviceHost(service)])
  ) as Record<ServiceName, string>;
  const client = new Macro({
    env: 'prod',
    // A placeholder: the frame drops it and attaches the real credential.
    token: 'artifact-page',
    hosts,
    fetch: transport as typeof fetch,
  });

  const runtime = {
    runtime: RUNTIME,
    /** Resolves once the frame has said who is looking. */
    ready,
    get theme() {
      return theme;
    },
    onThemeChange(listener: Listener<'light' | 'dark'>) {
      themeListeners.add(listener);
      return () => themeListeners.delete(listener);
    },
    /** The viewer's level and consent; read it to show controls as unavailable. */
    get viewer() {
      return viewer;
    },
    onViewerChange(listener: Listener<Viewer>) {
      viewerListeners.add(listener);
      return () => viewerListeners.delete(listener);
    },
    /** The properties the host embedding the page set. */
    get props() {
      return props;
    },
    onPropsChange(listener: Listener<Record<string, unknown>>) {
      propsListeners.add(listener);
      return () => propsListeners.delete(listener);
    },
    /** A read the artifact's owner shared, by the name the version declares. */
    async shared<T = unknown>(name: string): Promise<SharedRead<T>> {
      await ready;
      const answer = (await ask('macro:shared', { name })) as {
        shared: SharedRead<T>;
      };
      return answer.shared;
    },
    /**
     * Ask the routine the artifact's owner approved under `name` to run now,
     * so the data it writes into the artifact's database is current. It runs
     * at most once per the gap its owner approved, as its owner, and the page
     * passes it nothing. Resolves once the run ends (or at once when it ran
     * within the gap); read the database again after.
     */
    async refresh(name: string): Promise<Refresh> {
      await ready;
      const answer = (await ask('macro:refresh', { name: String(name) })) as {
        refresh: Refresh;
      };
      return answer.refresh;
    },
    /**
     * The viewer's own connected apps that the version names (`apps` in
     * its declaration). Calls run as the viewer, in their own account:
     * reads at once; a write only after the person confirms it in Macro, so
     * `call` resolves once they do. An app they have not connected is put to
     * them to connect first.
     */
    apps: Object.freeze({
      /** The app named `key`, to read its tools and call one. */
      get: (key: string) => client.connectedApps.own(String(key)),
      /** Each app the version names, and whether the viewer connected it. */
      async status(): Promise<AppStatus[]> {
        await ready;
        const connected = await client.connectedApps.mine();
        return declaredApps.map((key) => {
          const app = connected.find((candidate) => candidate.key === key);
          return { key, name: app?.name ?? key, connected: app !== undefined };
        });
      },
      /**
       * Ask the viewer, in Macro's dialog, to connect `key`; call it from a
       * click. Resolves once it is connected.
       */
      async connect(key: string): Promise<void> {
        await ready;
        await ask('macro:connectApp', { app: String(key) });
      },
    }),
    /** Open a link, after Macro shows the person where it goes. */
    async openUrl(url: string): Promise<void> {
      await ask('macro:openUrl', { url: String(url) });
    },
    /** Ask, in Macro's own dialog, for access to an item the viewer cannot open. */
    async requestAccess(entity: RefusedEntity): Promise<void> {
      await ask('macro:requestAccess', {
        entity: { type: String(entity.type), id: String(entity.id) },
      });
    },
    /** The refusal behind an error, to show in place of what failed. */
    refusal: refusalOf,
  };

  for (const [name, descriptor] of Object.entries(
    Object.getOwnPropertyDescriptors(runtime)
  )) {
    Object.defineProperty(client, name, { ...descriptor, enumerable: true });
  }

  // Tell the page's height to the host, so an embed can fit its content.
  const reportSize = () => {
    const height = Math.ceil(
      win.document.documentElement.getBoundingClientRect().height
    );
    post({ type: 'macro:size', height });
  };
  if (typeof ResizeObserver !== 'undefined') {
    new ResizeObserver(reportSize).observe(win.document.documentElement);
  }

  applyTheme(theme);
  post({ type: 'macro:ready', runtime: RUNTIME });
  return client as Macro & typeof runtime;
}
