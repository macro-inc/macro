import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/claude.ts';
import type { Delivery } from '../../capabilities/broadcast/broadcast.ts';
import {
  logStream,
  retryFirstMs,
  retryMostMs,
  spans,
  waitMs,
} from '../../capabilities/broadcast/config.ts';
import type { BroadcastPorts } from '../../capabilities/broadcast/context.ts';
import type { Log } from '../../context/log.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

type Needs = {
  readonly broadcast: Pick<BroadcastPorts, 'harness'>;
  readonly clock: Pick<Clock, 'sleep'>;
  readonly trace: Trace;
  readonly log: Pick<Log, 'event'>;
};

/**
 * Broadcasts from Macro staff, one at a time in `seq` order: pulled in a
 * long poll (one span per round). The handler acknowledges each once it is
 * decided and its state written, so one that failed comes back on the next
 * pull. A failed pull waits, doubling, before the next.
 */
export async function* pulledBroadcasts({
  broadcast: { harness },
  clock,
  trace,
  log,
}: Needs): AsyncGenerator<Delivery, never> {
  let retry = retryFirstMs;
  for (;;) {
    let deliveries: readonly Delivery[];
    try {
      deliveries = await trace(spans.poll, async (span) => {
        span.set('agent.broadcast.wait_ms', waitMs);
        try {
          const pulled = await harness.pull(waitMs);
          span.set('agent.broadcast.deliveries', pulled.deliveries.length);
          if (pulled.unreadable > 0)
            span.set('agent.broadcast.unreadable', pulled.unreadable);
          return pulled.deliveries;
        } catch (error) {
          span.fail?.('pull_failed');
          throw error;
        }
      });
      retry = retryFirstMs;
    } catch (error) {
      await log.event(logStream, {
        pull_error: String(error),
        retry_ms: retry,
      });
      await clock.sleep(retry);
      retry = Math.min(retry * 2, retryMostMs);
      continue;
    }
    yield* deliveries;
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
