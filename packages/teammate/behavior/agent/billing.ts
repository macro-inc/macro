/**
 * Wakes, as the harness knows them: each wake's model calls name the wake (the
 * vault's wake id), so the harness stamps them on it by its own clock, and the
 * wake says when it finished (`crates/billing/teammate_billing`).
 */
import { z } from 'zod';
import { askHarness, failure, type HarnessPorts } from '../context/harness.ts';
import { wakeIdAttribute } from './wake.ts';

/** The relay's path to the harness's finish route. */
const finishRoute = (wakeId: string) => `brain/teammate/wakes/${wakeId}/finish`;

/**
 * The finish route's answer: `finish` in
 * `services/agent_harness_service/src/teammates.rs` answers
 * `{ "finished": bool }`, false for a wake it never saw or already finished.
 */
export const FinishAnswer = z.object({ finished: z.boolean() });

/** What finishing came to. A wake the harness can't hear about still ends when it goes idle. */
export type WakeFinish =
  | { readonly outcome: 'finished' }
  | { readonly outcome: 'unknown' }
  | { readonly outcome: 'refused'; readonly status: number }
  | { readonly outcome: 'unreachable'; readonly error: string }
  | { readonly outcome: 'malformed' };

/** The span attribute a finish records its outcome in, beside the wake's id. */
const finishOutcome = 'agent.wake.finish.outcome';

/** Tell the harness the wake is done. Never throws. */
export const finishWake = (
  ports: HarnessPorts,
  wakeId: string
): Promise<WakeFinish> =>
  ports.trace('agent.wake.finish', async (span) => {
    span.set(wakeIdAttribute, wakeId);
    const answer = await askHarness(ports, finishRoute(wakeId), FinishAnswer, {
      body: {},
    });
    if (answer.outcome !== 'answered') {
      for (const [key, value] of Object.entries(failure(answer)))
        span.set(`agent.wake.finish.${key}`, value);
      return answer;
    }
    const finished: WakeFinish = answer.value.finished
      ? { outcome: 'finished' }
      : { outcome: 'unknown' };
    span.set(finishOutcome, finished.outcome);
    return finished;
  });

/**
 * The code the brain gateway puts in a model call's refusal when the payer
 * is out of AI credits: the error message's leading token
 * (`out_of_ai_credits: <text>`), the same for every provider. The runtime
 * reads only this; Pi never shows it a response header. The prose after
 * it is for people and may change.
 */
export const outOfCreditsCode = 'out_of_ai_credits';

/** The code as a token: not the tail of a longer word. */
const outOfCreditsToken = new RegExp(`(?:^|[^a-z_])${outOfCreditsCode}:`);

/**
 * Whether a wake ended on the gateway refusing a model call because its
 * payer is out of AI credits. A Pi wake's error carries the provider's
 * message after its own prefix (`provider_error: 403 {...}`), so the code is
 * matched wherever it starts a message, never the prose.
 */
export const outOfCredits = (error: string): boolean =>
  outOfCreditsToken.test(error);
