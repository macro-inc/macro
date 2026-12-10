import { EmailSendDraftNotRestored } from '@queries/email/send-queue';
import { expect, it } from 'vitest';
import { confirmUnscheduled } from './unschedule';

// When this fails, a schedule the service cancelled reaches the composer as a
// failed cancellation because only putting its draft back here failed.
it('turns a cancellation whose draft was not restored here into a cancelled outcome', async () => {
  const cause = new Error('local store unavailable');

  await expect(
    confirmUnscheduled(Promise.reject(new EmailSendDraftNotRestored(cause)))
  ).resolves.toEqual({ draftRestored: false, cause });
});

it('keeps a failed cancellation a failure', async () => {
  const refused = new Error('Delivery has already started');

  await expect(confirmUnscheduled(Promise.reject(refused))).rejects.toBe(
    refused
  );
});

it('reports nothing for a cancellation that restored its draft', async () => {
  await expect(confirmUnscheduled(Promise.resolve())).resolves.toBeUndefined();
});
