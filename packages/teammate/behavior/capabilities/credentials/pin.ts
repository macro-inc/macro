/**
 * Where a credential may go and how it is sent: the item's pinned use. Pure:
 * the agent's process checks every URL here before a value goes anywhere.
 */
import type { CredentialScheme, CredentialUse } from '../../contracts.ts';
import { maskSecrets, maskSecretsIn } from '../../redaction/index.ts';

export type { CredentialScheme, CredentialUse } from '../../contracts.ts';

/**
 * Whether `host` is one of the pinned `hosts`: the same name, or one label
 * under a wildcard (`*.slack.com` takes `wss-primary.slack.com`, not
 * `slack.com` nor `a.b.slack.com`), as a TLS certificate's wildcard does.
 */
export const pinned = (host: string, hosts: readonly string[]): boolean =>
  hosts.some((pin) => {
    if (!pin.startsWith('*.')) return host === pin;
    const parent = pin.slice(1);
    if (!host.endsWith(parent)) return false;
    const label = host.slice(0, host.length - parent.length);
    return label !== '' && !label.includes('.');
  });

/** A URL a credential may be sent to, and its host; or why it may not. */
export type Target =
  | { readonly kind: 'ok'; readonly url: URL; readonly host: string }
  | { readonly kind: 'refused'; readonly why: string };

/**
 * Checks a URL a credential would go to: `protocol` only (https for a
 * request, wss for a socket), no user name or password in it, and no port, so
 * the value goes only to the host's own TLS endpoint.
 */
export const target = (text: string, protocol: 'https:' | 'wss:'): Target => {
  const url = URL.canParse(text) ? new URL(text) : undefined;
  if (url === undefined) return { kind: 'refused', why: 'not a URL' };
  if (url.protocol !== protocol)
    return {
      kind: 'refused',
      why: `a credential goes only over ${protocol.slice(0, -1)}`,
    };
  if (url.username !== '' || url.password !== '')
    return { kind: 'refused', why: 'the URL carries a user name or password' };
  if (url.port !== '')
    return {
      kind: 'refused',
      why: 'a credential goes only to the default port',
    };
  return { kind: 'ok', url, host: url.hostname };
};

/** Why a host isn't one the item's value may go to, or undefined if it is. */
export const offPin = (host: string, use: CredentialUse): string | undefined =>
  pinned(host, use.hosts)
    ? undefined
    : `${host} isn't one of the hosts this credential is pinned to (${use.hosts.join(', ')})`;

/** The headers a request goes with: the script's, with the value added as the pin says. */
export const withCredential = (
  given: Readonly<Record<string, string>>,
  scheme: CredentialScheme,
  value: string
): Headers => {
  const headers = new Headers(given);
  if (scheme === 'bearer') headers.set('authorization', `Bearer ${value}`);
  else headers.set(scheme.header, value);
  return headers;
};

/** What stands in for a credential's own value wherever an answer echoes it. */
export const echoed = '[credential]';

/** `text` with every copy of `value` in it replaced, before anything else masks it. */
export const scrubbed = (text: string, value: string): string =>
  value === '' ? text : text.replaceAll(value, echoed);

/** Whether a content type is JSON (`application/json`, `application/problem+json`). */
const isJson = (contentType: string): boolean =>
  /^application\/(?:[\w.-]+\+)?json\b/i.test(contentType.trim());

/**
 * An answer's text as a script gets it: the value itself replaced wherever
 * it is echoed, then the secrets in it masked; parsed when it is JSON.
 */
export const maskedBody = (
  text: string,
  contentType: string,
  value: string
): { readonly body: unknown; readonly count: number } => {
  const clean = scrubbed(text, value);
  if (isJson(contentType)) {
    const parsed: unknown = (() => {
      try {
        return JSON.parse(clean);
      } catch {
        return undefined;
      }
    })();
    if (parsed !== undefined) {
      const masked = maskSecretsIn(parsed);
      return { body: masked.value, count: masked.count };
    }
  }
  const masked = maskSecrets(clean);
  return { body: masked.value, count: masked.count };
};

/** Headers as a script gets them: each value scrubbed and masked as a body is. */
export const maskedHeaders = (
  headers: Headers,
  value: string
): { readonly headers: Record<string, string>; readonly count: number } => {
  let count = 0;
  const out: Record<string, string> = {};
  headers.forEach((text, name) => {
    const masked = maskSecrets(scrubbed(text, value), name);
    count += masked.count;
    out[name] = masked.value;
  });
  return { headers: out, count };
};
