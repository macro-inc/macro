/**
 * The solver's settings: where the harness says which computer this is (for
 * the owner's screen link), and how long a solve may take. Nothing else in
 * the area names a path.
 */
import type { Config } from '../../context/config.ts';

/** The harness's file naming this computer's harness, under the agent's home (agent-screen core). */
const harnessIdPath = ['state', 'harness-id'] as const;

export type CaptchaConfig = {
  readonly harnessIdFile: string;
  /**
   * Most time one solve gets, both attempts included, before it answers
   * `timeout`: under the driver lease's staleness (`browser/driver.ts`).
   */
  readonly deadlineMs: number;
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
});
