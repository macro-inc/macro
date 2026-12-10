import { cancelEmailSend } from '@service-storage/email-send';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { cancelServerEmailSend } from './cancel-server-send';
import {
  type DraftLifecycleChange,
  subscribeToDraftLifecycleChanges,
} from './draft-lifecycle-events';
import { restoreSendWorkingCopy } from './send-draft-lifecycle';
import { EmailSendDraftNotRestored } from './send-queue';
import { refreshServerEmailSends, type ServerEmailSend } from './server-sends';

vi.mock('@service-storage/email-send', () => ({ cancelEmailSend: vi.fn() }));
vi.mock('./send-draft-lifecycle', () => ({
  restoreSendWorkingCopy: vi.fn(),
}));
vi.mock('./server-sends', () => ({
  refreshServerEmailSends: vi.fn(),
  serverSendAccount: () => 'account',
}));

const row: ServerEmailSend = {
  linkId: 'inbox',
  attempt: {
    attemptId: 'attempt',
    status: 'ACCEPTED',
    message: null,
    threadId: 'thread',
    sendTime: '2026-12-01T12:00:00Z',
  },
};

const cancelledMessage = {
  id: 'draft',
  draftGeneration: 2,
  threadId: 'thread',
  from: { email: 'ada@example.com' },
  subject: 'Lunch?',
  to: [],
  cc: [],
  bcc: [],
  replyingToId: 'parent',
  providerId: null,
  bodyHtmlSanitized: null,
  bodyText: 'See you there',
  bodyMacro: null,
};

beforeEach(() => {
  vi.mocked(cancelEmailSend).mockResolvedValue({
    status: 'CANCELLED',
    message: cancelledMessage,
  } as never);
  vi.mocked(restoreSendWorkingCopy).mockResolvedValue({
    draftId: 'draft',
  } as never);
  vi.mocked(refreshServerEmailSends).mockResolvedValue();
});

let restorations: DraftLifecycleChange[] = [];
let unsubscribe: VoidFunction | undefined;
beforeEach(() => {
  restorations = [];
  unsubscribe = subscribeToDraftLifecycleChanges((change) => {
    if (change.restoration) restorations.push(change);
  });
});

afterEach(() => {
  unsubscribe?.();
  vi.clearAllMocks();
});

it('restores the cancelled draft here and refreshes the list', async () => {
  await expect(cancelServerEmailSend(row)).resolves.toBeUndefined();

  expect(restorations).toEqual([
    expect.objectContaining({ draftId: 'draft', inboxId: 'inbox' }),
  ]);
  expect(refreshServerEmailSends).toHaveBeenCalledOnce();
});

// When this fails, a send the service cancelled is reported as a failed
// cancellation because only putting its draft back on this device failed.
it('says a cancelled send was cancelled when its draft could not be restored here', async () => {
  const cause = new Error('local store unavailable');
  vi.mocked(restoreSendWorkingCopy).mockRejectedValueOnce(cause);

  const outcome = await cancelServerEmailSend(row).catch(
    (error: unknown) => error
  );

  expect(outcome).toBeInstanceOf(EmailSendDraftNotRestored);
  expect((outcome as EmailSendDraftNotRestored).cause).toBe(cause);
  expect(restorations).toEqual([]);
  expect(refreshServerEmailSends).toHaveBeenCalledOnce();
});

it('still fails a cancellation the service refused', async () => {
  vi.mocked(cancelEmailSend).mockResolvedValueOnce({
    status: 'SENDING',
  } as never);

  const outcome = await cancelServerEmailSend(row).catch(
    (error: unknown) => error
  );

  expect(outcome).not.toBeInstanceOf(EmailSendDraftNotRestored);
  expect((outcome as Error).message).toBe(
    'Delivery has already started; cancellation was too late.'
  );
  expect(restoreSendWorkingCopy).not.toHaveBeenCalled();
});
