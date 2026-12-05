import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { MailboxArea } from '../../capabilities/mailbox/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the mailbox's events come from: `mail` is each message that arrived
 * in the agent's own mailbox, and on each (re)open of the stream, the ones
 * missed while it was down.
 */
export const mailboxSources = (context: Pick<MailboxArea, 'incomingMail'>) =>
  behavior().source({
    mail: maintenanceSource(source(context.incomingMail), 'replayable'),
  });
