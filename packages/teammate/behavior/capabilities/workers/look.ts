/**
 * One look at Macro for some workers: their sessions, and what they wait
 * on the agent for. Shared by the capability functions and the watch, so
 * both read a worker the same way.
 */
import { startGraceMinutes } from './config.ts';
import { statusOf, type WorkerStatus, within } from './decide.ts';
import type { WorkersContext } from './index.ts';
import { httpStatus } from './macro.ts';
import type { WorkerRecord } from './records.ts';

/**
 * Where each of these workers is, in order. A session Macro doesn't know
 * was never made: once its start's grace is over, that is its end. Any
 * other failure to read one is `unreadable`, never a throw, so one bad
 * session doesn't hide the rest.
 */
export const look = async (
  { workers, clock }: Pick<WorkersContext, 'workers' | 'clock'>,
  records: readonly WorkerRecord[]
): Promise<readonly WorkerStatus[]> => {
  if (records.length === 0) return [];
  const [live, waiting] = await Promise.all([
    workers.coding.live(),
    workers.coding.waiting(),
  ]);
  const running = new Set(live);
  const asking = new Map(waiting.map((item) => [item.sessionId, item]));
  const now = clock.now();
  return Promise.all(
    records.map(async ({ sessionId, startedAt }): Promise<WorkerStatus> => {
      const young = within(startedAt, now, startGraceMinutes);
      try {
        return statusOf(
          await workers.coding.observe(sessionId),
          asking.get(sessionId),
          { live: running.has(sessionId), young }
        );
      } catch (error) {
        if (httpStatus(error) === 404)
          return young
            ? { kind: 'starting' }
            : { kind: 'ended', by: 'unregistered', pullRequests: [] };
        return { kind: 'unreadable' };
      }
    })
  );
};
