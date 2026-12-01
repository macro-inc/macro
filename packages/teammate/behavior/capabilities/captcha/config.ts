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

export const captchaConfig = ({
  config,
  join,
  model = fallbackModel,
}: {
  readonly config: Pick<Config, 'home'>;
  readonly join: (...parts: readonly string[]) => string;
  /** Another model for the fallback; its price comes from the model catalog. */
  readonly model?: FallbackConfig['model'];
}): CaptchaConfig => ({
  harnessIdFile: join(config.home, ...harnessIdPath),
  deadlineMs: 300_000,
  // At the default model's price (input at its dearest, a long-lived cache
  // write at twice input) the worst case is 6 x (60k in + 1k out), about $0.75.
  fallback: {
    model,
    timeoutMs: 60_000,
    maxTurns: 6,
    maxOutputTokens: 1_024,
    inputCeilingTokens: 60_000,
  },
});
