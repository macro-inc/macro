/**
 * The agent harness's routes for the teammate's connected apps, reached as
 * the teammate: in a script's process through the relay, which swaps its
 * capability for the agent's key. One function sends a request and says
 * what came back; `failure` maps a refusal's status to a value. Nothing here
 * throws for a refusal, and a failure never quotes what the harness or the
 * app sent.
 */
import type {
  ConnectedApp as WireApp,
  ConnectedToolResult as WireResult,
  ConnectedToolSearch as WireSearch,
  ConnectedTool as WireTool,
} from '@macro-inc/sdk/generated/agent-harness';
import { match, P } from 'ts-pattern';
import { z } from 'zod';
import { keyHeader, relayRefusalHeader } from '../../context/relay.ts';
import { defaultRetryAfterMs } from './config.ts';
import { harnessKinds } from './guarded.ts';

/** Where the harness is (the relay's `agent-harness` address, or the real one), and the key to present. */
export type Endpoint = { readonly origin: string; readonly key: string };

/** The header a script names its wake in, so the relay counts its calls against that wake. */
export const wakeHeader = 'x-muppet-wake-id';

// Checked at run time, since a script can reach around the types, and tied
// to the harness's generated wire types, so a change to its spec fails the
// type-check here.
export const ConnectedApp = z.object({
  kind: z.enum(harnessKinds),
  key: z.string().min(1),
  name: z.string(),
}) satisfies z.ZodType<WireApp>;

export const ConnectedTool = z.object({
  name: z.string().min(1),
  description: z.string().nullish(),
  inputSchema: z.record(z.string(), z.unknown()),
}) satisfies z.ZodType<WireTool>;

export const Apps = z.array(ConnectedApp);
export const Tools = z.array(ConnectedTool);

export const SearchAnswer = z.object({
  matches: z.array(z.object({ app: ConnectedApp, tool: ConnectedTool })),
  unsearched: z.array(ConnectedApp),
}) satisfies z.ZodType<WireSearch>;

export const CallAnswer = z.object({
  isError: z.boolean(),
  content: z.array(z.record(z.string(), z.unknown())),
  structuredContent: z.record(z.string(), z.unknown()).nullish(),
}) satisfies z.ZodType<WireResult>;

/** Why a request didn't give an answer: every way it can fail, as a value. */
export type Failure =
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
  /** No answer: `reason` is this process's own error, never the far side's words. */
  | { readonly kind: 'unreachable'; readonly reason: string }
  /** The agent's address or key for the target isn't available: `reason` says why. */
  | { readonly kind: 'no_endpoint'; readonly reason: string }
  /** The answer was longer than `answerBytes`, and wasn't read. */
  | { readonly kind: 'too_large' }
  | { readonly kind: 'timed_out' };

export type HarnessPorts = {
  readonly fetch: (request: Request) => Promise<Response>;
  readonly endpoint: () => Promise<Endpoint>;
  /** A signal that aborts after `ms`: the call's deadline. */
  readonly deadline: (ms: number) => AbortSignal;
  /** The most of an answer that is read: past it, the answer is given up. */
  readonly answerBytes: number;
};

export type Harness = {
  readonly send: (request: {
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

/** An error thrown here, as a short reason: its message, or its kind. */
const reasonOf = (error: unknown): string =>
  error instanceof Error && error.message !== '' ? error.message : 'an error';

/** The reason the agent's relay gave for refusing, if it gave one. */
const relayReason = (json: unknown): string =>
  typeof json === 'object' &&
  json !== null &&
  'reason' in json &&
  typeof json.reason === 'string'
    ? json.reason
    : "the agent's relay refused the request";

export const harness = (ports: HarnessPorts): Harness => ({
  send: async ({ wake, method, path, query, body, timeoutMs, traceparent }) => {
    let where: Endpoint;
    try {
      where = await ports.endpoint();
    } catch (error) {
      return { kind: 'no_endpoint', reason: reasonOf(error) };
    }
    const { origin, key } = where;
    const headers = new Headers({ [keyHeader]: key });
    if (wake !== undefined) headers.set(wakeHeader, wake);
    if (body !== undefined) headers.set('content-type', 'application/json');
    if (traceparent !== undefined) headers.set('traceparent', traceparent);
    const search =
      query === undefined ? '' : `?${new URLSearchParams(query).toString()}`;
    const signal = ports.deadline(timeoutMs);
    try {
      const init: RequestInit = { method, headers, signal };
      if (body !== undefined) init.body = JSON.stringify(body);
      const response = await ports.fetch(
        new Request(`${origin.replace(/\/+$/, '')}/${path}${search}`, init)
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
    } catch (error) {
      return signal.aborted
        ? { kind: 'timed_out' }
        : { kind: 'unreachable', reason: reasonOf(error) };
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

/** What the relay's own refusal means: a guard or a cap said no, or it couldn't check. */
const relayFailure = (status: number, json: unknown): Failure =>
  match(status)
    .with(404, (): Failure => ({ kind: 'not_found' }))
    .when(
      (code) => code >= 500,
      (): Failure => ({ kind: 'upstream_failed', reason: relayReason(json) })
    )
    .otherwise((): Failure => ({ kind: 'refused', reason: relayReason(json) }));

/** What the harness's answer of `status` means. */
const harnessFailure = (status: number, retryAfter: string | null): Failure =>
  match(status)
    .with(404, (): Failure => ({ kind: 'not_found' }))
    .with(
      429,
      (): Failure => ({
        kind: 'rate_limited',
        retryAfterMs: retryAfterMs(retryAfter),
      })
    )
    .with(
      400,
      (): Failure => ({
        kind: 'refused',
        reason: 'Macro refused the request as malformed',
      })
    )
    .with(
      P.union(401, 403),
      (): Failure => ({
        kind: 'refused',
        reason: "Macro refused: this account can't use connected apps",
      })
    )
    .when(
      (code) => code >= 500,
      (): Failure => ({
        kind: 'upstream_failed',
        reason: "the app or Macro didn't answer",
      })
    )
    .otherwise(
      (): Failure => ({
        kind: 'upstream_failed',
        reason: 'Macro answered unexpectedly',
      })
    );

/** What a request that didn't succeed means. */
export const failure = (sent: Sent): Failure =>
  match(sent)
    .with(
      { kind: 'unreachable' },
      ({ reason }): Failure => ({
        kind: 'upstream_failed',
        reason: `Macro couldn't be reached (${reason})`,
      })
    )
    .with(
      { kind: 'no_endpoint' },
      ({ reason }): Failure => ({
        kind: 'upstream_failed',
        reason: `the agent can't reach Macro: ${reason}`,
      })
    )
    .with(
      { kind: 'timed_out' },
      (): Failure => ({ kind: 'upstream_failed', reason: 'no answer in time' })
    )
    .with(
      { kind: 'too_large' },
      (): Failure => ({
        kind: 'upstream_failed',
        reason: 'the answer was too large to read',
      })
    )
    .with({ kind: 'answered', byRelay: true }, ({ status, json }) =>
      relayFailure(status, json)
    )
    .with({ kind: 'answered', byRelay: false }, ({ status, retryAfter }) =>
      harnessFailure(status, retryAfter)
    )
    .exhaustive();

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
