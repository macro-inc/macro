/**
 * The agent, held still while Macro staff have stopped it: no wake starts,
 * whatever its event. A notice that comes during the stop is kept by the
 * broadcast handler and woken after the resume, so nothing waits here.
 */
import type { Agent } from '@macro-inc/muppet/core/agent';
import { stoppedPrefix } from '../capabilities/broadcast/stop.ts';

export const haltedError = `${stoppedPrefix}Macro staff stopped all teammates, so this wake did not run.`;

export const halted = ({
  agent,
  stopped,
}: {
  readonly agent: Agent;
  /** Whether a stop stands now; asked before every wake. */
  readonly stopped: () => Promise<boolean>;
}): Agent => ({
  wake: async (wake) =>
    (await stopped())
      ? { kind: 'failed', error: haltedError }
      : agent.wake(wake),
});
