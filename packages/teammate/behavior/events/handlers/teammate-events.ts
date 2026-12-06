import { behavior } from '@macro-inc/muppet/core/behavior';
import type { LoggedEvent } from '@macro-inc/sdk/generated/agent-harness';
import { match } from 'ts-pattern';
import type { Base } from '../../context/index.ts';
import {
  teammateEventsLog,
  type teammateEventsSources,
} from '../sources/teammate-events.ts';

/** Handling one server event, in the trace of the producer that emitted it. */
const deliverSpan = 'teammate.event.deliver';

/**
 * The area that still hears of each kind its own way, until it moves onto
 * this log: until then the event is only logged here.
 */
export const handledBy = (event: LoggedEvent) =>
  match(event)
    .with({ kind: 'message.posted' }, () => 'chat' as const)
    .with({ kind: 'mail.received' }, () => 'mailbox' as const)
    .with({ kind: 'computer.control_taken' }, () => 'screen' as const)
    .with({ kind: 'computer.control_returned' }, () => 'screen' as const)
    .with({ kind: 'usage.restored' }, () => 'budget' as const)
    // Each area resyncs from its own source of truth already.
    .with({ kind: 'events.overflowed' }, () => 'resync' as const)
    .exhaustive();

/**
 * Every server event, logged by kind, seq and id (never its payload) in a
 * `teammate.event.deliver` span that parents on the event's trace.
 */
export const teammateEventsHandlers = (
  sources: ReturnType<typeof teammateEventsSources>
) =>
  behavior<Pick<Base, 'log' | 'trace'>>()
    .use(sources)
    .on(
      (sources) => sources.teammateEvents,
      async (event, { log, trace }) =>
        trace(
          deliverSpan,
          async (span) => {
            span.set('teammate.event.kind', event.kind);
            span.set('teammate.event.seq', event.seq);
            span.set('teammate.event.id', event.id);
            const area = handledBy(event);
            span.set('teammate.event.handled_by', area);
            await log.event(teammateEventsLog, {
              event: event.kind,
              seq: event.seq,
              id: event.id,
              handled_by: area,
            });
          },
          event.traceparent ?? undefined
        )
    );
