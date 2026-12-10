import { EmailSendDraftNotRestored } from '@queries/email/send-queue';
import type { EmailUnscheduled } from '../context/compose-capabilities';

/** A send the service cancelled stays cancelled when only the local restore failed. */
export async function confirmUnscheduled(
  cancel: Promise<unknown>
): Promise<EmailUnscheduled> {
  try {
    await cancel;
  } catch (error) {
    if (error instanceof EmailSendDraftNotRestored)
      return { draftRestored: false, cause: error.cause };
    throw error;
  }
  return undefined;
}
