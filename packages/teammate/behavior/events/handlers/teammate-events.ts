import { behavior } from '@macro-inc/muppet/core/behavior';
import type { LoggedEvent } from '@macro-inc/sdk/generated/agent-harness';
import { match } from 'ts-pattern';
import type { MailboxArea } from '../../capabilities/mailbox/context.ts';
import type { Base } from '../../context/index.ts';
import {
  teammateEventsLog,
  type teammateEventsSources,
} from '../sources/teammate-events.ts';

/** Handling one server event, in the trace of the producer that emitted it. */
const deliverSpan = 'teammate.event.deliver';

/**
 * The area each kind is for. Mail is handled here; the others still hear
 * of their kind their own way until they move onto this log, so their
 * events are only logged.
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
 * What one event does beyond being logged: `mail.received` catches the
 * mailbox up (its arrivals carry what the turn needs), in the event's trace.
 */
const handle = (
  event: LoggedEvent,
  { mailReceived }: Pick<MailboxArea, 'mailReceived'>
): Promise<void> =>
  match(event)
    .with({ kind: 'mail.received' }, ({ payload, traceparent }) =>
      mailReceived({
        messageId: payload.messageId,
        traceparent: traceparent ?? undefined,
      })
    )
    .with(
      { kind: 'message.posted' },
      { kind: 'computer.control_taken' },
      { kind: 'computer.control_returned' },
      { kind: 'usage.restored' },
      { kind: 'events.overflowed' },
      async () => undefined
    )
    .exhaustive();

/**
 * Every server event, logged by kind, seq and id (never its payload) in a
 * `teammate.event.deliver` span that parents on the event's trace, then
 * handled by its area where it has moved onto this log.
 */
export const teammateEventsHandlers = (
  sources: ReturnType<typeof teammateEventsSources>
) =>
  behavior<Pick<Base, 'log' | 'trace'> & Pick<MailboxArea, 'mailReceived'>>()
    .use(sources)
    .on(
      (sources) => sources.teammateEvents,
      async (event, { log, trace, mailReceived }) =>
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
            await handle(event, { mailReceived });
          },
          event.traceparent ?? undefined
        )
    );
