/**
 * How a script's process gets its wake's origin sealed. Only the agent's
 * process holds the seal key and knows its running wakes, so a script asks
 * it over the relay at `/local/origin/seal`, behind the relay's capability,
 * with its wake's token (a random secret its process was started with):
 * the agent's process seals that wake's origin, handed on, for what the
 * script names (a job, a schedule). A token for a wake that has ended seals
 * nothing.
 */
import { z } from 'zod';
import {
  handedBy,
  Sealed,
  type Seals,
  type WakeOrigins,
  type WakeSealer,
  wakeTokenVariable,
} from '../agent/origin.ts';
import type { Trace } from '../agent/trace.ts';

/** The name the agent's process serves sealing under (`/local/origin`). */
export const routeName = 'origin';
const sealPath = 'seal';

const Asked = z.object({ token: z.string(), bound: z.string() });
const Answer = z.object({ sealed: Sealed.nullable() });

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/** The span of each seal request, and how it ended. */
export const sealSpan = 'agent.origin.seal';
export const sealOutcomeAttribute = 'agent.origin.seal.outcome';

/** How a seal request ended: sealed, a token for no running wake, or not a seal request. */
type SealOutcome = 'sealed' | 'no_wake' | 'bad_request';

/** The agent's side: seals the origin of the wake a token is for. */
export const sealHandler =
  ({
    origins,
    seals,
    trace,
  }: {
    readonly origins: Pick<WakeOrigins, 'byToken'>;
    readonly seals: Pick<Seals, 'seal'>;
    readonly trace: Trace;
  }) =>
  (request: Request): Promise<Response> =>
    trace(sealSpan, async (span) => {
      const ended = (outcome: SealOutcome, response: Response) => {
        span.set(sealOutcomeAttribute, outcome);
        if (outcome === 'bad_request') span.fail?.(outcome);
        return response;
      };
      const path = new URL(request.url).pathname.split('/').slice(3).join('/');
      if (path !== sealPath)
        return ended(
          'bad_request',
          json(404, { error: 'no such origin route' })
        );
      if (request.method !== 'POST')
        return ended('bad_request', json(405, { error: 'sealing takes POST' }));
      const asked = Asked.safeParse(
        await request.json().catch(() => undefined)
      );
      if (!asked.success)
        return ended('bad_request', json(400, { error: 'not a seal request' }));
      const origin = origins.byToken(asked.data.token);
      if (origin === undefined)
        return ended('no_wake', json(200, { sealed: null }));
      return ended(
        'sealed',
        json(200, {
          sealed: await seals.seal(handedBy(origin), asked.data.bound),
        })
      );
    });

/** A script's side: asks the agent's process to seal for this process's wake. */
export const sealClient = ({
  environment,
  relay,
  keyHeader,
  send,
}: {
  readonly environment: Readonly<Record<string, string | undefined>>;
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
}): WakeSealer => {
  const wakeToken = environment[wakeTokenVariable];
  return async (bound) => {
    if (wakeToken === undefined || wakeToken === '') return undefined;
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${sealPath}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', [keyHeader]: token },
        body: JSON.stringify({ token: wakeToken, bound }),
      })
    );
    // Work handed over must never quietly lose who asked: an answer that
    // doesn't read throws.
    const answer = Answer.parse(await response.json());
    return answer.sealed ?? undefined;
  };
};
