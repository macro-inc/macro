import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/trace.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import type { MailLedger } from '../../capabilities/mailbox/arrivals.ts';
import {
  type MailboxArea,
  mailboxLog,
} from '../../capabilities/mailbox/context.ts';
import type { Arrival } from '../../capabilities/mailbox/macro.ts';
import {
  arrivedWake,
  screenedNotice,
} from '../../capabilities/mailbox/prompt.ts';
import type { Log } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { mailboxSources } from '../sources/mailbox.ts';
import { millisecondsSince, recordOutcome } from './outcome.ts';

/** A mail turn: from its start to its end, in the trace of the server's arrival. */
const turnSpan = 'mailbox.turn';

/** What a mail turn uses of the context. */
export type Mailing = {
  readonly mailLedger: Pick<MailLedger, 'claim' | 'done'>;
  readonly log: Pick<Log, 'event'>;
  readonly clock: Pick<Clock, 'now'>;
  readonly trace: Trace;
  readonly wake: (request: string) => Promise<Woke>;
  /** DM the owner, with no model turn. */
  readonly tellOwner: (text: string) => Promise<void>;
};

/**
 * One mail turn: wakes the agent once for mail that arrived, as a child of
 * the server's trace, and records the message handled however the turn
 * ended. The message must be claimed first.
 *
 * Mail the provider rates a high injection risk wakes no model: the owner is
 * told in a DM that it was screened out, and why.
 */
export const mailTurn = (arrival: Arrival, context: Mailing): Promise<void> => {
  const { mailLedger, log, clock, trace } = context;
  const { messageId, injectionRisk } = arrival;
  const started = clock.now();
  return trace(
    turnSpan,
    async (span) => {
      span.set('mailbox.message_id', messageId);
      span.set('mailbox.injection_risk', injectionRisk);
      span.set('mailbox.turn.caught_up', arrival.traceparent === undefined);
      const queued = millisecondsSince(arrival.receivedAt, started);
      if (queued !== undefined) span.set('mailbox.turn.queued_ms', queued);
      if (injectionRisk === 'high') {
        await context.tellOwner(screenedNotice(arrival));
        span.set('mailbox.turn.result', 'told_owner');
        await log.event(mailboxLog, {
          message_id: messageId,
          injection_risk: injectionRisk,
          result: 'told_owner',
        });
        return;
      }
      const woke = await context
        .wake(arrivedWake(arrival))
        .catch(
          (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
        );
      recordOutcome(span, turnSpan, woke);
      span.set('mailbox.turn.result', woke.kind);
      await log.event(mailboxLog, {
        message_id: messageId,
        injection_risk: injectionRisk,
        result: woke.kind,
      });
    },
    arrival.traceparent
  ).finally(() => mailLedger.done(messageId));
};

/**
 * Mail arrived: its turn, started, or undefined and no wake when the
 * message was handled or a turn for it is running.
 */
export const mailArrived = async (
  arrival: Arrival,
  context: Mailing
): Promise<{ readonly turn: Promise<void> } | undefined> =>
  (await context.mailLedger.claim(arrival.messageId))
    ? { turn: mailTurn(arrival, context) }
    : undefined;

export const mailboxHandlers = (sources: ReturnType<typeof mailboxSources>) =>
  behavior<
    MailboxArea &
      Pick<Mailing, 'log' | 'clock' | 'trace'> & {
        readonly chat: Pick<Chat, 'dm'>;
        readonly config: { readonly owner: string };
      }
  >()
    .use(sources)
    // Wakes the agent for mail that arrived. It doesn't wait for the turn, so
    // one long turn never holds up the next message's.
    .on(
      (sources) => sources.mail,
      async (arrival, context) => {
        const started = await mailArrived(arrival, {
          ...context,
          tellOwner: async (text) => {
            await context.chat.dm(context.config.owner, text);
          },
        });
        if (started === undefined) return;
        void trackMaintenanceTask(() =>
          started.turn.catch((error: unknown) =>
            context.log.event(mailboxLog, {
              message_id: arrival.messageId,
              failed: 'bookkeeping',
              error: String(error),
            })
          )
        );
      }
    );
