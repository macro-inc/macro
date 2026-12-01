/**
 * The agent harness's routes for the teammate's connected apps, reached as
 * the teammate: in a script's process through the relay, which swaps its
 * capability for the agent's key; and the relay's own route to the stdio
 * servers the agent's process hosts. One function sends a request and says
 * what came back; `failure` maps a refusal's status to a value. Nothing here
 * throws for a refusal, and a failure never quotes what the harness or the
 * app sent.
 */
import { z } from 'zod';
import { relayRefusalHeader } from '../../context/relay.ts';
import { defaultRetryAfterMs } from './config.ts';

/** Where the harness is (the relay's `agent-harness` address, or the real one), and the key to present. */
export type Endpoint = { readonly origin: string; readonly key: string };

/** Who answers: the agent harness, or the relay itself (its hosted stdio servers). */
export type Target = 'harness' | 'relay';

/** The code the relay's 403 carries when the owner hasn't turned a stdio server on. */
export const notEnabledCode = 'not_enabled';

/** The stdio servers the relay can reach: in the image's catalog and turned on by the owner. */
export const StdioServers = z.array(
  z.object({ name: z.string(), description: z.string() })
);

/** The header a Macro user key travels in. */
export const keyHeader = 'x-macro-user-api-key';

/** The header a script names its wake in, so the relay counts its calls against that wake. */
export const wakeHeader = 'x-muppet-wake-id';

export const ConnectedApp = z.object({
  kind: z.enum(['app', 'custom']),
  key: z.string().min(1),
  name: z.string(),
});

export const ConnectedTool = z.object({
  name: z.string().min(1),
  description: z.string().nullish(),
  inputSchema: z.record(z.string(), z.unknown()),
});

export const Apps = z.array(ConnectedApp);
export const Tools = z.array(ConnectedTool);

export const SearchAnswer = z.object({
  matches: z.array(z.object({ app: ConnectedApp, tool: ConnectedTool })),
  unsearched: z.array(ConnectedApp),
});

export const CallAnswer = z.object({
  isError: z.boolean(),
  content: z.array(z.record(z.string(), z.unknown())),
  structuredContent: z.record(z.string(), z.unknown()).nullish(),
});

/** Why a request didn't give an answer: every way it can fail, as a value. */
export type Failure =
  /** The server isn't turned on for you: ask your owner to turn it on in your Connections settings. */
  | { readonly kind: 'not_connected' }
  /** Macro refused the request: `reason` says why, in a sentence for you. */
  | { readonly kind: 'refused'; readonly reason: string }
  /** No such app or server, or no such tool on it. */
  | { readonly kind: 'not_found' }
  /** Too many calls: it did not run. Wait `retryAfterMs` before trying again. */
  | { readonly kind: 'rate_limited'; readonly retryAfterMs: number }
  /**
   * The app or the harness didn't answer, or answered something unreadable.
   * For a call, whether it ran is unknown: check before repeating anything
   * that changes something.
   */
  | { readonly kind: 'upstream_failed'; readonly reason: string };

export type Sent =
  | {
      readonly kind: 'answered';
      readonly status: number;
      readonly json: unknown;
      readonly bytes: number;
      readonly retryAfter: string | null;
      /** Set when the agent's relay answered itself, not the service. */
      readonly byRelay: boolean;
    }
  | { readonly kind: 'unreachable' }
  /** The answer was longer than `answerBytes`, and wasn't read. */
  | { readonly kind: 'too_large' }
  | { readonly kind: 'timed_out' };

export type HarnessPorts = {
  readonly fetch: (request: Request) => Promise<Response>;
  readonly endpoint: (target: Target) => Promise<Endpoint>;
  /** A signal that aborts after `ms`: the call's deadline. */
  readonly deadline: (ms: number) => AbortSignal;
  /** The most of an answer that is read: past it, the answer is given up. */
  readonly answerBytes: number;
};

export type Harness = {
  readonly send: (request: {
    /** The harness (the default), or the relay's stdio servers. */
    readonly target?: Target;
    /** The wake this process runs in, if any. */
    readonly wake?: string;
    readonly method: 'GET' | 'POST';
    readonly path: string;
    readonly query?: Readonly<Record<string, string>>;
    readonly body?: unknown;
    readonly timeoutMs: number;
    readonly traceparent: string | undefined;
  }) => Promise<Sent>;
};

/** A response's body as text, read only up to `limit` bytes: undefined past it. */
const bounded = async (
  response: Response,
  limit: number
): Promise<string | undefined> => {
  const reader = response.body?.getReader();
  if (reader === undefined) return '';
  const chunks: Uint8Array[] = [];
  let read = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    read += value.byteLength;
    if (read > limit) {
      await reader.cancel().catch(() => undefined);
      return undefined;
    }
    chunks.push(value);
  }
  const whole = new Uint8Array(read);
  let at = 0;
  for (const chunk of chunks) {
    whole.set(chunk, at);
    at += chunk.byteLength;
  }
  return new TextDecoder().decode(whole);
};

/** The reason the agent's relay gave for refusing, if it gave one. */
const relayReason = (json: unknown): string =>
  typeof json === 'object' &&
  json !== null &&
  'reason' in json &&
  typeof json.reason === 'string'
    ? json.reason
    : "the agent's relay refused the request";

export const harness = (ports: HarnessPorts): Harness => ({
  send: async ({
    target = 'harness',
    wake,
    method,
    path,
    query,
    body,
    timeoutMs,
    traceparent,
  }) => {
    const where = await ports.endpoint(target).catch(() => undefined);
    if (where === undefined) return { kind: 'unreachable' };
    const { origin, key } = where;
    const headers = new Headers({ [keyHeader]: key });
    if (wake !== undefined) headers.set(wakeHeader, wake);
    if (body !== undefined) headers.set('content-type', 'application/json');
    if (traceparent !== undefined) headers.set('traceparent', traceparent);
    const search =
      query === undefined ? '' : `?${new URLSearchParams(query).toString()}`;
    const signal = ports.deadline(timeoutMs);
    try {
      const response = await ports.fetch(
        new Request(`${origin.replace(/\/+$/, '')}/${path}${search}`, {
          method,
          headers,
          body: body === undefined ? undefined : JSON.stringify(body),
          signal,
        })
      );
      const text = await bounded(response, ports.answerBytes);
      if (text === undefined) return { kind: 'too_large' };
      const json: unknown = (() => {
        try {
          return text === '' ? undefined : JSON.parse(text);
        } catch {
          return undefined;
        }
      })();
      return {
        kind: 'answered',
        status: response.status,
        json,
        bytes: new TextEncoder().encode(text).length,
        retryAfter: response.headers.get('retry-after'),
        byRelay: response.headers.has(relayRefusalHeader),
      };
    } catch {
      return signal.aborted ? { kind: 'timed_out' } : { kind: 'unreachable' };
    }
  },
});

/** Milliseconds from a Retry-After header's seconds, or the default when it names none. */
const retryAfterMs = (header: string | null): number => {
  const seconds = Number(header ?? '');
  return header !== null &&
    header.trim() !== '' &&
    Number.isFinite(seconds) &&
    seconds >= 0
    ? Math.round(seconds * 1000)
    : defaultRetryAfterMs;
};

/** What a request that didn't succeed means. */
export const failure = (sent: Sent): Failure => {
  if (sent.kind === 'unreachable')
    return { kind: 'upstream_failed', reason: "Macro couldn't be reached" };
  if (sent.kind === 'timed_out')
    return { kind: 'upstream_failed', reason: 'no answer in time' };
  if (sent.kind === 'too_large')
    return {
      kind: 'upstream_failed',
      reason: 'the answer was too large to read',
    };
  const { status } = sent;
  // The relay's own answer: a guard or a cap said no, or it couldn't check.
  if (sent.byRelay)
    return status === 404
      ? { kind: 'not_found' }
      : status >= 500
        ? { kind: 'upstream_failed', reason: relayReason(sent.json) }
        : { kind: 'refused', reason: relayReason(sent.json) };
  if (status === 404) return { kind: 'not_found' };
  if (status === 429)
    return {
      kind: 'rate_limited',
      retryAfterMs: retryAfterMs(sent.retryAfter),
    };
  if (status === 400)
    return {
      kind: 'refused',
      reason: 'Macro refused the request as malformed',
    };
  const json = sent.json;
  if (
    status === 403 &&
    typeof json === 'object' &&
    json !== null &&
    'code' in json &&
    json.code === notEnabledCode
  )
    return { kind: 'not_connected' };
  if (status === 401 || status === 403)
    return {
      kind: 'refused',
      reason: "Macro refused: this account can't use connected apps",
    };
  if (status >= 500)
    return {
      kind: 'upstream_failed',
      reason: "the app or Macro didn't answer",
    };
  return { kind: 'upstream_failed', reason: 'Macro answered unexpectedly' };
};

/** The parsed answer of a request that succeeded, or why there is none. */
export const answer = <Value>(
  sent: Sent,
  schema: z.ZodType<Value>
): { readonly kind: 'ok'; readonly value: Value } | Failure => {
  if (sent.kind !== 'answered' || sent.status < 200 || sent.status >= 300)
    return failure(sent);
  const parsed = schema.safeParse(sent.json);
  return parsed.success
    ? { kind: 'ok', value: parsed.data }
    : { kind: 'upstream_failed', reason: 'Macro answered unexpectedly' };
};
