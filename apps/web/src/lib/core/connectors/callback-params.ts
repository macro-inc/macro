import { Result } from 'neverthrow';
import { z } from 'zod';

/**
 * Where the connector service's hosted connect flow returns the browser:
 * `<web origin>/app/connectors/callback/{kind}/{id}[/{account}]`. The service
 * replaces that URL's query with `session={id}`, plus `confirm={code}` when
 * the flow parked a grant; a flow that failed comes back with `session` alone.
 *
 * `session` opens the hosted page and `confirm` spends the parked grant, so
 * both are bearer values: they leave the address bar before anything else in
 * the page runs (`captureConnectorCallback`, the first thing `index.tsx`
 * does), and live only in memory, or in this tab's sessionStorage across a
 * sign-in.
 */

/** The page's path under the app's base, as the route table declares it. */
export const CONNECTOR_CALLBACK_SEGMENT = 'connectors/callback';

export const SESSION_PARAM = 'session';
export const CONFIRM_PARAM = 'confirm';

/** What the address said, before the bearer values left it. */
export type ConnectorCallback = {
  /** The connector key: `{kind}/{id}`. */
  key: string;
  /** The managed account it was connected for; the viewer's own without. */
  account?: string;
  session: string;
  /** Absent when the flow failed. */
  confirm?: string;
};

const CALLBACK_PATH =
  /\/connectors\/callback\/([^/]+)\/([^/]+)(?:\/([^/]+))?\/?$/;

const decode = (segment: string): string | undefined => {
  try {
    return decodeURIComponent(segment);
  } catch {
    return undefined;
  }
};

/** The connector a callback path names, if `pathname` is one. */
export function callbackTarget(
  pathname: string
): { key: string; account?: string } | undefined {
  const match = CALLBACK_PATH.exec(pathname);
  if (!match) return undefined;
  const [, kind, id, account] = match;
  const decodedAccount = account === undefined ? undefined : decode(account);
  if (account !== undefined && !decodedAccount) return undefined;
  return {
    key: `${kind}/${id}`,
    ...(decodedAccount ? { account: decodedAccount } : {}),
  };
}

/** The callback `url` carries, if it is one with a session. */
export function parseConnectorCallback(
  url: URL
): ConnectorCallback | undefined {
  const target = callbackTarget(url.pathname);
  const session = url.searchParams.get(SESSION_PARAM);
  if (!target || !session) return undefined;
  const confirm = url.searchParams.get(CONFIRM_PARAM);
  return { ...target, session, ...(confirm ? { confirm } : {}) };
}

/** `url` without the bearer values, or undefined when it has none. */
export function withoutCallbackSecrets(url: URL): URL | undefined {
  if (
    !url.searchParams.has(SESSION_PARAM) &&
    !url.searchParams.has(CONFIRM_PARAM)
  )
    return undefined;
  const clean = new URL(url);
  clean.searchParams.delete(SESSION_PARAM);
  clean.searchParams.delete(CONFIRM_PARAM);
  return clean;
}

type AddressBar = {
  location: { href: string };
  history: Pick<History, 'replaceState' | 'state'>;
};

let captured: ConnectorCallback | undefined;

/**
 * On a callback page, take `session` and `confirm` out of the address bar
 * (keeping the history entry) and hold them for the page. Anything else is
 * left alone. Returns what it took.
 */
export function captureConnectorCallback(
  bar: AddressBar = window
): ConnectorCallback | undefined {
  const url = new URL(bar.location.href);
  if (!callbackTarget(url.pathname)) return undefined;
  const clean = withoutCallbackSecrets(url);
  if (!clean) return undefined;
  bar.history.replaceState(bar.history.state, '', clean.href);
  captured = parseConnectorCallback(url);
  return captured;
}

/** What `captureConnectorCallback` took, once: a second read gets nothing. */
export function takeCapturedCallback(): ConnectorCallback | undefined {
  const value = captured;
  captured = undefined;
  return value;
}

/** Holds a callback across a sign-in, in this tab only. */
const PENDING_KEY = 'macro:connector-callback';

type Storage = Pick<globalThis.Storage, 'getItem' | 'setItem' | 'removeItem'>;

const defaultStorage = (): Storage | undefined => {
  try {
    return window.sessionStorage;
  } catch {
    return undefined;
  }
};

/** Keep `callback` while the user signs in; false when storage is blocked. */
export function holdForSignIn(
  callback: ConnectorCallback,
  storageOf: () => Storage | undefined = defaultStorage
): boolean {
  const storage = storageOf();
  if (!storage) return false;
  try {
    storage.setItem(PENDING_KEY, JSON.stringify(callback));
    return true;
  } catch {
    return false;
  }
}

const HELD_CALLBACK = z.object({
  key: z.string(),
  account: z.string().optional(),
  session: z.string(),
  confirm: z.string().optional(),
});

const parseJson = Result.fromThrowable(
  (raw: string): unknown => JSON.parse(raw),
  () => ({ kind: 'invalid-json' as const })
);

/**
 * The callback held across a sign-in for `target`, once. A held callback for
 * another connector is dropped: it is no longer what the user is doing.
 */
export function takeHeldCallback(
  target: { key: string; account?: string },
  storageOf: () => Storage | undefined = defaultStorage
): ConnectorCallback | undefined {
  const storage = storageOf();
  if (!storage) return undefined;
  let raw: string | null;
  try {
    raw = storage.getItem(PENDING_KEY);
    storage.removeItem(PENDING_KEY);
  } catch {
    return undefined;
  }
  if (!raw) return undefined;
  const json = parseJson(raw);
  if (json.isErr()) return undefined;
  const parsed = HELD_CALLBACK.safeParse(json.value);
  if (!parsed.success) return undefined;
  const held = parsed.data;
  if (held.key !== target.key || held.account !== target.account)
    return undefined;
  return held;
}
