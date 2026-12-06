import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import { incomingMail, mailLedger, withLinks } from './arrivals.ts';
import { sdkMailArrivals, sdkMailbox } from './macro.ts';

/** The owner of the mailbox's state directories. */
const owner = 'mailbox';
/** Which messages woke the agent, and where catching up resumes: `state/run/mailbox/handled.json`. */
const handledFile = 'handled.json';
export const mailboxLog = 'mailbox';

/**
 * The mailbox area's context: `mailbox`, the agent's own email; `mailLedger`,
 * the messages it was woken for; `incomingMail`, mail as it arrives;
 * `mailReceived`, told each `mail.received` server event.
 */
export const mailboxContext = ({
  macro,
  trace,
  disk,
  join,
  state,
  log,
}: Pick<Base, 'macro' | 'trace' | 'disk' | 'join' | 'state' | 'log'>) => {
  const mailbox = sdkMailbox({ macro, trace });
  const ledger = mailLedger({
    file: join(state.run(owner), handledFile),
    disk,
  });
  const incoming = incomingMail({
    arrivals: sdkMailArrivals({ macro }),
    ledger,
    failed: (error) =>
      void log.event(mailboxLog, {
        catch_up: 'failed',
        error: error instanceof Error ? error.name : 'unknown',
      }),
  });
  return behavior().decorate({
    mailbox,
    mailLedger: ledger,
    mailReceived: incoming.received,
    incomingMail: withLinks(incoming.arrivals, mailbox.read, {
      failed: (messageId, error) =>
        void log.event(mailboxLog, {
          message_id: messageId,
          links: 'unread',
          error: error instanceof Error ? error.message : 'unknown',
        }),
    }),
  });
};

export type MailboxArea = ContextOf<ReturnType<typeof mailboxContext>>;
