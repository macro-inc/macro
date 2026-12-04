import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/trace.ts';
import type { Wakes } from '../../agent/wakes.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { deliveryIn, type Receipts } from '../../capabilities/chat/receipts.ts';
import type { MailLedger } from '../../capabilities/mailbox/arrivals.ts';
import {
  type MailboxArea,
  mailboxLog,
} from '../../capabilities/mailbox/context.ts';
import type { Arrival, Mailbox } from '../../capabilities/mailbox/macro.ts';
import { mailSaid } from '../../capabilities/mailbox/people.ts';
import {
  arrivedWake,
  screenedNotice,
  unansweredNotice,
} from '../../capabilities/mailbox/prompt.ts';
import type { BehaviorSettingsPorts } from '../../capabilities/settings/context.ts';
import type { Log } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { People } from '../../contracts.ts';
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
  /** The owner's DM, where a turn that answered nobody tells them. */
  readonly ownerDm: () => Promise<string>;
  /** What the turn's wake sent, by its own receipts. */
  readonly receipts: Pick<Receipts, 'of' | 'clear'>;
  readonly wakes: Pick<Wakes, 'of'>;
  /** Whether a turn that answered nobody tells the owner (`reportUnansweredMail`). */
  readonly behaviorSettings: Pick<BehaviorSettingsPorts, 'read'>;
};

/**
 * Whether the wake that ran for `arrival` sent an email or posted in the
 * owner's DM, by its own receipts. A wake that never started answered
 * nobody.
 */
const answered = async (
  arrival: Arrival,
  { ownerDm, receipts, wakes }: Pick<Mailing, 'ownerDm' | 'receipts' | 'wakes'>
): Promise<boolean> => {
  const wakeId = wakes.of(arrival);
  if (wakeId === undefined) return false;
  const sent = await receipts.of(wakeId);
  await receipts.clear(wakeId);
  return (
    sent.some(({ kind }) => kind === 'email') ||
    deliveryIn(sent, await ownerDm()) === 'posted'
  );
};

/**
 * One mail turn: wakes the agent once for mail that arrived, as a child of
 * the server's trace, and records the message handled however the turn
 * ended. The message must be claimed first.
 *
 * Mail the provider rates a high injection risk wakes no model: the owner is
 * told in a DM that it was screened out, and why. A turn that ends with no
 * email sent and nothing said to the owner tells the owner what the agent
 * made of the mail, so mail never ends in silence.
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
      const unanswered =
        woke.kind === 'done' && !(await answered(arrival, context));
      const silent =
        unanswered &&
        (await context.behaviorSettings.read()).settings.reportUnansweredMail;
      span.set('mailbox.turn.unanswered', unanswered);
      span.set('mailbox.turn.told_owner', silent);
      if (silent)
        await context.tellOwner(unansweredNotice(arrival, woke.reply));
      await log.event(mailboxLog, {
        message_id: messageId,
        injection_risk: injectionRisk,
        result: woke.kind,
        ...(silent ? { told_owner: 'unanswered' } : {}),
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

/**
 * Whoever wrote the mail is someone the agent has dealt with: the people
 * area sees them, with no model. Mail screened out never reached the agent.
 */
export const seeSender = async (
  arrival: Arrival,
  {
    mailbox,
    people,
    clock,
  }: {
    readonly mailbox: Pick<Mailbox, 'read' | 'info'>;
    readonly people: Pick<People, 'appraise'>;
    readonly clock: Pick<Clock, 'now'>;
  }
): Promise<void> => {
  if (arrival.injectionRisk === 'high') return;
  const mail = await mailbox.read(arrival.messageId);
  const said = mailSaid(
    mail,
    (await mailbox.info()).address,
    clock.now().toString()
  );
  if (said === undefined) return;
  people.appraise({
    channelId: `mail:${mail.threadId ?? mail.id}`,
    messages: [said],
    unproven: true,
  });
};

export const mailboxHandlers = (sources: ReturnType<typeof mailboxSources>) =>
  behavior<
    MailboxArea &
      Pick<
        Mailing,
        'log' | 'clock' | 'trace' | 'receipts' | 'wakes' | 'behaviorSettings'
      > & {
        readonly chat: Pick<Chat, 'dm' | 'dmChannel'>;
        readonly config: { readonly owner: string };
        readonly people: Pick<People, 'appraise'>;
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
          ownerDm: () => context.chat.dmChannel(context.config.owner),
        });
        if (started === undefined) return;
        void trackMaintenanceTask(() =>
          seeSender(arrival, context).catch((error: unknown) =>
            context.log.event(mailboxLog, {
              message_id: arrival.messageId,
              failed: 'people',
              error: error instanceof Error ? error.name : 'unknown',
            })
          )
        );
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
