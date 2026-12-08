import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { MailboxArea } from '../../capabilities/mailbox/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the mailbox's events come from: `mail` is each message Macro let
 * wake the agent, found by the catch-up at start and the one each
 * `mail.received` server event runs (`handlers/teammate-events.ts`).
 */
export const mailboxSources = (context: Pick<MailboxArea, 'incomingMail'>) =>
  behavior().source({
    mail: maintenanceSource(source(context.incomingMail), 'replayable'),
  });
