/**
 * The solver's settings: where the harness says which computer this is (for
 * the owner's screen link), and how long a solve may take. Nothing else in
 * the area names a path.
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
  /** The fallback's model and caps (`fallback.ts`). */
  readonly fallback: FallbackConfig;
};

/** The fallback's model unless one is given: small and quick, as a short look at a page needs. */
export const fallbackModel = {
  provider: 'anthropic',
  id: 'claude-haiku-4-5',
} as const;

/**
 * The default model's worst-case turn: about 20k tokens in (snapshots and
 * a few screenshots) and 2k out, rounded up.
 */
export const fallbackTurnUsd = 0.05;

export const captchaConfig = ({
  config,
  join,
  fallback = { model: fallbackModel, turnUsd: fallbackTurnUsd },
}: {
  readonly config: Pick<Config, 'home'>;
  readonly join: (...parts: readonly string[]) => string;
  /** Another model for the fallback, given with its own worst-case turn cost: the two change together. */
  readonly fallback?: Pick<FallbackConfig, 'model' | 'turnUsd'>;
}): CaptchaConfig => ({
  harnessIdFile: join(config.home, ...harnessIdPath),
  deadlineMs: 300_000,
  fallback: { ...fallback, timeoutMs: 60_000, maxTurns: 6 },
});
