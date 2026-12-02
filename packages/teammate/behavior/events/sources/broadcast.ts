import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import {
  logStream,
  retryFirstMs,
  retryMostMs,
  spans,
  waitMs,
} from '../../capabilities/broadcast/config.ts';
import type { BroadcastPorts } from '../../capabilities/broadcast/context.ts';
import type { Pull } from '../../capabilities/broadcast/harness.ts';
import type { Base } from '../../context/index.ts';
import type { Log } from '../../context/log.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

type Needs = {
  readonly broadcast: Pick<BroadcastPorts, 'harness'>;
  readonly clock: Pick<Clock, 'sleep'>;
  readonly trace: Base['trace'];
  readonly log: Pick<Log, 'event'>;
};

/**
 * Each pull from the harness, in a long poll (one span per round): its
 * deliveries in `seq` order and the standing stop or resume. The handler
 * acknowledges what it handled once its state is written, so what failed
 * comes back on the next pull. A pull that failed, or held nothing it
 * could read, waits, doubling, before the next, so the loop never spins.
 */
export async function* pulledBroadcasts({
  broadcast: { harness },
  clock,
  trace,
  log,
}: Needs): AsyncGenerator<Pull, never> {
  let retry = retryFirstMs;
  const wait = async (): Promise<void> => {
    await clock.sleep(retry);
    retry = Math.min(retry * 2, retryMostMs);
  };
  for (;;) {
    let pulled: Pull;
    try {
      pulled = await trace(spans.poll, async (span) => {
        span.set('agent.broadcast.wait_ms', waitMs);
        try {
          const got = await harness.pull(waitMs);
          span.set('agent.broadcast.deliveries', got.deliveries.length);
          span.set('agent.broadcast.standing', got.standing?.kind ?? 'none');
          const unreadable = got.received - got.deliveries.length;
          if (unreadable > 0)
            span.set('agent.broadcast.unreadable', unreadable);
          return got;
        } catch (error) {
          span.fail?.('pull_failed');
          throw error;
        }
      });
    } catch (error) {
      await log.event(logStream, {
        pull_error: String(error),
        retry_ms: retry,
      });
      await wait();
      continue;
    }
    yield pulled;
    if (pulled.received > 0 && pulled.deliveries.length === 0) await wait();
    else retry = retryFirstMs;
  }
}

/**
 * Where broadcasts come from. Lazy: nothing is pulled until it is read.
 * Replayable: one not acknowledged before a restart is pulled again.
 */
export const broadcastSources = (context: Needs) =>
  behavior().source({
    broadcasts: maintenanceSource(
      source(pulledBroadcasts(context)),
      'replayable'
    ),
  });
