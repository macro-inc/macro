import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/claude.ts';
import {
  logStream,
  retryFirstMs,
  retryMostMs,
  spans,
  waitMs,
} from '../../capabilities/computer/config.ts';
import type { ComputerPorts } from '../../capabilities/computer/context.ts';
import type { PulledEvent } from '../../capabilities/computer/harness.ts';
import type { Log } from '../../context/log.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

type Needs = {
  readonly computer: ComputerPorts;
  readonly clock: Pick<Clock, 'sleep'>;
  readonly trace: Trace;
  readonly log: Pick<Log, 'event'>;
};

export type { PulledEvent };

/**
 * The harness's computer events, one at a time: pulled in a long poll (one
 * span per round), each acknowledged once every handler has finished it. A
 * failed pull waits, doubling, before the next; one that can't be
 * acknowledged comes back later, and the handler skips what it has seen.
 */
export async function* pulledEvents({
  computer: { harness },
  clock,
  trace,
  log,
}: Needs): AsyncGenerator<PulledEvent, never> {
  let retry = retryFirstMs;
  for (;;) {
    let events: readonly PulledEvent[];
    try {
      events = await trace(spans.poll, async (span) => {
        span.set('agent.computer.wait_ms', waitMs);
        try {
          const { events: got, unreadable } = await harness.pull(waitMs);
          span.set('agent.computer.events', got.length);
          if (unreadable > 0) span.set('agent.computer.unreadable', unreadable);
          return got;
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
    for (const pulled of events) {
      yield pulled;
      await harness
        .ack([pulled.id])
        .catch((error: unknown) =>
          log.event(logStream, { id: pulled.id, ack_error: String(error) })
        );
    }
  }
}

/** Where computer events come from: the harness's take-overs and hand-backs. Lazy: nothing is pulled until it is read. */
export const computerSources = (context: Needs) =>
  behavior().source({
    computerEvents: maintenanceSource(
      source(pulledEvents(context)),
      'replayable'
    ),
  });
