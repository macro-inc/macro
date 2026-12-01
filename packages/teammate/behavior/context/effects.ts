/**
 * Side effects recorded in the session of the run that made them
 * (`agent/pi/effects.ts`): the teammate's process holds each running wake's
 * session (`effectLedger`), and a script's process reaches it through the
 * relay's `/local/effects` (`relayedEffects`). Outside a wake's script (the agent's
 * own handlers, `bin/agent`), an effect simply runs.
 */
import { createHash } from 'node:crypto';
import { z } from 'zod';
import {
  commitEffect,
  EffectAnswer,
  EffectCommit,
  type EffectSession,
  EffectStart,
  startEffect,
} from '../agent/pi/effects.ts';
import { localPrefix } from './relay.ts';

/** The local route effects are served at, by the teammate's own process (`Base.serve`). */
export const effectsRoute = 'effects';

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex');

/** What a capability gives to have an effect recorded. */
export type EffectAsk<Made> = {
  /** What it does, e.g. `chat.send`. */
  readonly effect: string;
  /** An opaque id of what it acts on, e.g. a channel id. */
  readonly target?: string;
  /** What makes this action this one, e.g. the text sent. Hashed, never stored. */
  readonly content: string;
  /** Does it, with the action's id to send downstream, and returns what it made and its reference. */
  readonly act: (actionId: string | undefined) => Promise<{
    readonly made: Made;
    readonly ref: string;
  }>;
  /** What it made, from the reference of an earlier time it was done. */
  readonly again: (ref: string) => Made;
};

/** Runs a capability's side effect, recorded in its run's session when there is one. */
export type Effects = {
  readonly run: <Made>(ask: EffectAsk<Made>) => Promise<Made>;
};

/** Effects outside any wake's script: they run, unrecorded. */
export const unrecorded: Effects = {
  run: async ({ act }) => (await act(undefined)).made,
};

const EffectRequest = z.discriminatedUnion('phase', [
  EffectStart.extend({ phase: z.literal('started') }),
  EffectCommit.extend({ phase: z.literal('committed') }),
]);

/** The teammate's process: the sessions of the runs in flight, by wake. */
export const effectLedger = () => {
  const running = new Map<string, EffectSession>();
  return {
    attach: (wakeId: string, session: EffectSession): void => {
      running.set(wakeId, session);
    },
    detach: (wakeId: string): void => {
      running.delete(wakeId);
    },
    /** The relay's `/local/effects`: a script's start or commit. */
    serve: async (given: Request): Promise<Response> => {
      if (given.method !== 'POST')
        return Response.json({ error: 'effects are posted' }, { status: 405 });
      const request = EffectRequest.safeParse(
        await given.json().catch(() => undefined)
      );
      if (!request.success)
        return Response.json({ error: 'not an effect' }, { status: 400 });
      const session = running.get(request.data.wakeId);
      // A wake that has ended, or none: the effect runs unrecorded.
      if (session === undefined)
        return Response.json({ error: 'no such run' }, { status: 404 });
      if (request.data.phase === 'started')
        return Response.json(startEffect(session, request.data, sha256));
      commitEffect(session, request.data);
      return Response.json({});
    },
  };
};

/** A script's process: its effects go to its run's session through the relay. */
export const relayedEffects = ({
  relay,
  wakeId,
  invocationId,
  fetch: send,
}: {
  readonly relay: { readonly url: string; readonly token: string };
  readonly wakeId: string;
  readonly invocationId: string;
  readonly fetch: (request: Request) => Promise<Response>;
}): Effects => {
  const post = (body: object) =>
    send(
      new Request(
        `${relay.url.replace(/\/+$/, '')}/${localPrefix}/${effectsRoute}`,
        {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            'x-macro-user-api-key': relay.token,
          },
          body: JSON.stringify(body),
        }
      )
    );
  return {
    run: async ({ effect, target, content, act, again }) => {
      const asked = await post({
        phase: 'started',
        wakeId,
        invocationId,
        effect,
        ...(target === undefined ? {} : { target }),
        key: sha256(content),
      });
      // The run that started this script has ended: there is no session to record in.
      if (asked.status === 404) return (await act(undefined)).made;
      if (!asked.ok)
        throw new Error(
          `the relay refused to record ${effect}: ${asked.status}`
        );
      const answer = EffectAnswer.parse(await asked.json());
      if (answer.done) {
        if (answer.ref === undefined)
          throw new Error(
            `${effect} was done before, with nothing to show for it`
          );
        return again(answer.ref);
      }
      const { made, ref } = await act(answer.actionId);
      await post({
        phase: 'committed',
        wakeId,
        invocationId,
        actionId: answer.actionId,
        effect,
        ...(target === undefined ? {} : { target }),
        ref,
      });
      return made;
    },
  };
};
