import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import { fileIssue, type IssuePorts } from '../issues/wire.ts';
import { mailArrivals, mailLedger } from './arrivals.ts';
import { reportingEmptyReads } from './empty.ts';
import { sdkMailArrivals, sdkMailbox, sdkMailEvents } from './macro.ts';

/** The owner of the mailbox's state directories. */
const owner = 'mailbox';
/** Which messages woke the agent, and where catching up resumes: `state/run/mailbox/handled.json`. */
const handledFile = 'handled.json';
export const mailboxLog = 'mailbox';

/**
 * The mailbox area's context: `mailbox`, the agent's own email; `mailLedger`,
 * the messages it was woken for; `incomingMail`, mail as it arrives. A read
 * that comes back with an empty body is reported to Macro's engineers.
 */
export const mailboxContext = (
  {
    macro,
    trace,
    disk,
    join,
    state,
    log,
  }: Pick<Base, 'macro' | 'trace' | 'disk' | 'join' | 'state' | 'log'>,
  /** Where an email Macro hands over empty is reported. */
  issues: IssuePorts
) => {
  const mailbox = reportingEmptyReads(sdkMailbox({ macro, trace }), (issue) =>
    fileIssue(issues, issue, 'mailbox')
  );
  const ledger = mailLedger({
    file: join(state.run(owner), handledFile),
    disk,
  });
  return behavior().decorate({
    mailbox,
    mailLedger: ledger,
    incomingMail: mailArrivals({
      events: sdkMailEvents({ macro }),
      arrivals: sdkMailArrivals({ macro }),
      ledger,
      failed: (error) =>
        void log.event(mailboxLog, {
          catch_up: 'failed',
          error: error instanceof Error ? error.name : 'unknown',
        }),
    }),
  });
};

export type MailboxArea = ContextOf<ReturnType<typeof mailboxContext>>;
