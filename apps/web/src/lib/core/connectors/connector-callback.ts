/**
 * Where the connector service sends the browser back after a connect: one
 * fixed redirect URI, `<web origin>/app/connectors/callback`, carrying
 * `code`, `state` and `iss` (RFC 6749 §4.1.2, RFC 9207), or `error` when the
 * user declined or the flow failed.
 *
 * `code` and `state` are bearer values, so they leave the address bar before
 * anything else in the page runs (`captureConnectorCallback`, imported first
 * by `index.tsx`) and live only in memory until the page posts them.
 */

const RESPONSE_PARAMS = [
  'code',
  'state',
  'iss',
  'error',
  'error_description',
] as const;

const CALLBACK_PATH = /\/connectors\/callback\/?$/;

/** What the redirect carried: `code` on success, `error` on failure. */
export type ConnectorCallback = {
  state: string;
  code?: string;
  iss?: string;
  error?: string;
};

/** The callback `url` carries, if it is one the page can post. */
export function parseConnectorCallback(
  url: URL
): ConnectorCallback | undefined {
  if (!CALLBACK_PATH.test(url.pathname)) return undefined;
  const get = (name: string) => url.searchParams.get(name) || undefined;
  const state = get('state');
  if (!state) return undefined;
  const code = get('code');
  const error = get('error');
  if ((code === undefined) === (error === undefined)) return undefined;
  return { state, code, error, iss: get('iss') };
}

type AddressBar = {
  location: { href: string };
  history: Pick<History, 'replaceState' | 'state'>;
};

let captured: ConnectorCallback | undefined;

/**
 * On the callback page, take the response parameters out of the address bar
 * and keep them for the page. Anything else is left alone.
 */
export function captureConnectorCallback(
  bar: AddressBar = window
): ConnectorCallback | undefined {
  const url = new URL(bar.location.href);
  if (!CALLBACK_PATH.test(url.pathname)) return undefined;
  if (!RESPONSE_PARAMS.some((name) => url.searchParams.has(name)))
    return undefined;
  const clean = new URL(url);
  for (const name of RESPONSE_PARAMS) clean.searchParams.delete(name);
  bar.history.replaceState(bar.history.state, '', clean.href);
  captured = parseConnectorCallback(url);
  return captured;
}

/** What `captureConnectorCallback` took, once. */
export function takeCapturedCallback(): ConnectorCallback | undefined {
  const value = captured;
  captured = undefined;
  return value;
}
