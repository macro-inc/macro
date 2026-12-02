import {
  type StopFlag,
  stop,
  stopReason,
} from '../../capabilities/broadcast/stop.ts';
import type { Guard } from '../guard.ts';

/**
 * Refuses every tool call while Macro staff have stopped the teammate. It
 * reads this process's flag: the broadcast handler sets it in the agent's
 * process, and `bin/agent guard` sets it from the state file first.
 */
export const broadcastStopGuard = (flag: Pick<StopFlag, 'stopped'>): Guard => ({
  name: 'broadcast-stop',
  check: () => (flag.stopped() ? stopReason : undefined),
});

export const broadcastStop = broadcastStopGuard(stop);
