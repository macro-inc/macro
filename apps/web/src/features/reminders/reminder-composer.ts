import type { EmailEntity } from '@entity';
import { type DialogHandle, openDialog } from '@ui';
import { EmailReminderComposer } from './views/email-reminder-composer';

/** Every email entry point shares the same command menu. */
export function openReminderComposer(
  entity: Pick<EmailEntity, 'id' | 'name' | 'type'>,
  options?: { onCreated?: () => void | Promise<void> }
): DialogHandle {
  return openDialog(EmailReminderComposer, {
    entity,
    onCreated: options?.onCreated,
  });
}
