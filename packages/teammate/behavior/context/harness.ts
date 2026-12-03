/**
 * The harness's teammate routes (`/brain/teammate/*`, in
 * `services/agent_harness_service/src/teammates.rs`), reached through the
 * agent's relay, which swaps the relay's capability for the agent's key.
 * Every call answers with a value, never a throw.
 */
import type { z } from 'zod';
import type { Trace } from '../agent/trace.ts';
import { wakeHeader } from './wake-header.ts';

/**
 * How long a call to the harness may take before it is given up as
 * unreachable. Every wake waits on one when it finishes, and a script on one
 * when it writes the work log, so a harness that hangs must never hold them.
 */
export const harnessTimeoutMs = 5_000;

/** The agent's relay to Macro, how to send through it, and its spans. */
export type HarnessPorts = {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly fetch: (request: Request) => Promise<Response>;
  readonly trace: Trace;
  /** How long a call may take (`harnessTimeoutMs`; tests shorten it). */
  readonly timeoutMs: number;
};

/** What a route answered, read against its Rust response type. */
export type Answer<Value> =
  | { readonly outcome: 'answered'; readonly value: Value }
  /** The harness refused it: its status. */
  | { readonly outcome: 'refused'; readonly status: number }
  /** No answer: the relay or the harness unreachable, or out of time. */
  | { readonly outcome: 'unreachable'; readonly error: string }
  /** An answer that isn't the route's type: the two sides disagree. */
  | { readonly outcome: 'malformed' };

/** A call that got no answer of the route's type. */
export type Unanswered = Exclude<
  Answer<unknown>,
  { readonly outcome: 'answered' }
>;

/** What a failed answer was, for a log line or a span. */
export const failure = (
  answer: Unanswered
): Record<string, string | number> => {
  switch (answer.outcome) {
    case 'refused':
      return { outcome: 'refused', status: answer.status };
    case 'unreachable':
      return { outcome: 'unreachable', error: answer.error };
    case 'malformed':
      return { outcome: 'malformed' };
  }
};

/** An error as a short line: its name and message, never a stack. */
const errorLine = (error: unknown): string =>
  error instanceof Error ? `${error.name}: ${error.message}` : 'unknown';

/** A call that ran out of time: given up as unreachable. */
const timedOut: Unanswered = {
  outcome: 'unreachable',
  error: 'TimeoutError: the harness did not answer in time',
};

/**
 * POST `body` to `route` (under `brain/`), in the wake `wakeId` names when
 * given. The whole call, the relay and the body included, gives up after
 * `timeoutMs`, whether or not the fetch honours its abort signal.
 */
export const askHarness = <Value>(
  ports: Pick<HarnessPorts, 'relay' | 'fetch' | 'timeoutMs'>,
  route: string,
  answer: z.ZodType<Value>,
  request: {
    readonly body: unknown;
    readonly wakeId?: string | undefined;
  }
): Promise<Answer<Value>> => {
  const controller = new AbortController();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const expired = new Promise<Answer<Value>>((resolve) => {
    timer = setTimeout(() => {
      controller.abort();
      resolve(timedOut);
    }, ports.timeoutMs);
  });
  return Promise.race([
    ask(ports, route, answer, request, controller.signal),
    expired,
  ]).finally(() => clearTimeout(timer));
};

const ask = async <Value>(
  { relay, fetch }: Pick<HarnessPorts, 'relay' | 'fetch'>,
  route: string,
  answer: z.ZodType<Value>,
  {
    body,
    wakeId,
  }: {
    readonly body: unknown;
    readonly wakeId?: string | undefined;
  },
  signal: AbortSignal
): Promise<Answer<Value>> => {
  let response: Response;
  try {
    const { url, token } = await relay();
    response = await fetch(
      new Request(`${url.replace(/\/+$/, '')}/${route}`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${token}`,
          'content-type': 'application/json',
          ...(wakeId === undefined ? {} : { [wakeHeader]: wakeId }),
        },
        body: JSON.stringify(body),
        signal,
      })
    );
  } catch (error) {
    return { outcome: 'unreachable', error: errorLine(error) };
  }
  if (!response.ok) return { outcome: 'refused', status: response.status };
  // A body that isn't JSON is no answer of the route's type either: malformed.
  const json = await response.json().catch(() => undefined);
  const parsed = answer.safeParse(json);
  if (!parsed.success) return { outcome: 'malformed' };
  return { outcome: 'answered', value: parsed.data };
};
