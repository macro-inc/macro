/**
 * The solver's settings: where the harness says which computer this is (for
 * the owner's screen link), how long a solve may take, how long the page's
 * own submit is watched for after it, and the fallback's model and caps.
 * Nothing else in the area names a path.
 */
import type { Config } from '../../context/config.ts';
import type { FallbackConfig } from './fallback.ts';

/** The harness's file naming this computer's harness, under the agent's home (agent-screen core). */
const harnessIdPath = ['state', 'harness-id'] as const;

export type CaptchaConfig = {
  readonly harnessIdFile: string;
  /**
   * Most time one solve gets, both attempts included, before it answers
   * `timeout`: under the driver lease's staleness (`browser/driver.ts`).
   */
  readonly deadlineMs: number;
  /**
   * How often a running solve looks for the owner taking over the screen:
   * once they do, it stops waiting on the solver and the check is theirs.
   */
  readonly ownerPollMs: number;
  /** The fallback's model and caps (`fallback.ts`). */
  readonly fallback: FallbackConfig;
  /**
   * How long the solved tab is watched, after a solve that didn't navigate,
   * for the page's own submit (`submit.ts`).
   */
  readonly submitWatchMs: number;
};

export const captchaConfig = ({
  config,
  join,
}: {
  readonly config: Pick<Config, 'home'>;
  readonly join: (...parts: readonly string[]) => string;
}): CaptchaConfig => ({
  harnessIdFile: join(config.home, ...harnessIdPath),
  deadlineMs: 300_000,
  ownerPollMs: 1_000,
  // The vision role reads screenshots; a teammate's `config/models.json` may
  // change its model, whose price comes from the model catalog. At $1 in and
  // $5 out per million tokens (input at its dearest, a long-lived cache write
  // at twice input) the worst case is 10 x (60k in + 1k out), about $1.25.
  // A tile grid takes a recognize, a turn of clicks and a verify per round,
  // and a grid that fades in new tiles takes more than one round.
  fallback: {
    role: 'vision',
    timeoutMs: 60_000,
    maxTurns: 10,
    maxOutputTokens: 1_024,
    inputCeilingTokens: 60_000,
  },
  submitWatchMs: 120_000,
});
