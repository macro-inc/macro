import {
  EmailSendCancellationPending,
  EmailSendCancellationTooLate,
  EmailSendDeliveryUnconfirmed,
  EmailSendDraftNotRestored,
  type EmailSendIntent,
} from '@queries/email/send-queue';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import { endUndoSend } from './primitives/undo-send-claim';
import { runQueuedUndoSend, runUndoSend } from './undo-send';

const mocks = vi.hoisted(() => ({
  read: vi.fn(),
  confirm: vi.fn(),
  promise: vi.fn(async (pending: Promise<unknown>) => await pending),
  success: vi.fn(),
  failure: vi.fn(),
  alert: vi.fn(),
  error: vi.fn(),
  setAttr: vi.fn(),
  span: vi.fn(
    async (_name: string, run: (span: unknown) => Promise<unknown>) =>
      await run({ setAttr: mocks.setAttr, error: vi.fn() })
  ),
  unschedule: vi.fn(),
}));
vi.mock('@core/component/Toast/Toast', () => ({ toast: mocks }));
vi.mock('@macro-inc/observability', () => ({ Telemetry: mocks }));
vi.mock('@queries/client', () => ({
  queryClient: { invalidateQueries: vi.fn() },
}));
vi.mock('@queries/email/integration', () => ({
  unscheduleEmailMessage: mocks.unschedule,
}));
vi.mock('@queries/soup/cache', () => ({}));
vi.mock('./primitives/prepare-email-body', () => ({}));
vi.mock('@queries/email/send-queue', () => ({
  readEmailSendIntents: mocks.read,
  cancelEmailSendAndConfirm: mocks.confirm,
  EmailSendCancellationPending: class extends Error {},
  EmailSendCancellationTooLate: class extends Error {},
  EmailSendDeliveryUnconfirmed: class extends Error {
    constructor() {
      super(
        'Delivery unconfirmed; check your sent mail. We will not resend automatically.'
      );
    }
  },
  EmailSendDraftNotRestored: class extends Error {},
}));

const intent: EmailSendIntent = {
  uuid: 'attempt',
  dispatchVersion: 2,
  phase: 'pending',
  locallyCancelled: false,
  metadata: {
    kind: 'email-send-v1',
    payload: {
      input: {
        attempt: { attemptId: 'attempt', linkId: 'inbox' },
        message: {
          draftId: 'draft',
          subject: 'Approved subject',
          to: [],
          cc: [],
          bcc: [],
        },
        attachmentIds: [],
        forwardedAttachmentIds: [],
      },
      draft: {
        draftId: 'draft',
        threadDbId: 'thread',
        senderLinkId: 'inbox',
        senderEmail: 'sender@example.com',
        optimisticBodyHtml: null,
        subject: 'Approved subject',
        to: [],
      },
    },
  },
};

const onUndone = vi.fn();
const options = { draftId: 'draft', attemptId: intent.uuid, onUndone };
beforeEach(() => {
  vi.clearAllMocks();
  endUndoSend(options.draftId);
  mocks.read.mockResolvedValue([intent]);
  mocks.confirm.mockResolvedValue(undefined);
  mocks.unschedule.mockResolvedValue(ok(undefined));
});

it('restores the persisted cancellation and reopens the draft after navigation disposes the composer', async () => {
  const undo = createRoot((dispose) => {
    const undo = () => runQueuedUndoSend(options);
    dispose();
    return undo;
  });
  await undo();
  expect(mocks.confirm).toHaveBeenCalledWith(intent);
  expect(onUndone).toHaveBeenCalledOnce();
  expect(mocks.success).toHaveBeenCalledWith('Send cancelled');
  await undo();
  expect(mocks.confirm).toHaveBeenCalledOnce();
});

it('keeps unconfirmed cancellation locked, gives feedback, and allows a confirmed retry', async () => {
  mocks.confirm.mockRejectedValueOnce(new EmailSendCancellationPending());
  await runQueuedUndoSend(options);
  expect(onUndone).not.toHaveBeenCalled();
  expect(mocks.failure).not.toHaveBeenCalled();
  expect(mocks.alert).toHaveBeenCalledWith('Cancellation pending', {
    subtext: 'Waiting for confirmation',
  });
  await runQueuedUndoSend(options);
  expect(onUndone).toHaveBeenCalledOnce();
  expect(mocks.success).toHaveBeenCalledWith('Send cancelled');
});

it.each([
  [
    new EmailSendCancellationTooLate(),
    'Too late to undo',
    { subtext: 'Delivery has already started' },
  ],
  [new Error('storage unavailable'), 'Failed to undo send', undefined],
  [
    new EmailSendDeliveryUnconfirmed(),
    'Delivery unconfirmed; check your sent mail. We will not resend automatically.',
    undefined,
  ],
])(
  'shows cancellation failures and allows retry: %s',
  async (error, message, toastOptions) => {
    mocks.confirm.mockRejectedValueOnce(error);
    await runQueuedUndoSend(options);
    if (toastOptions) {
      expect(mocks.failure).toHaveBeenCalledWith(message, toastOptions);
    } else {
      expect(mocks.failure).toHaveBeenCalledWith(message);
    }
    expect(mocks.error).toHaveBeenCalledWith(error, {
      'email_send.undo.step': 'cancel',
      'email_send.undo.thrown': 'Error',
    });
    expect(mocks.success).not.toHaveBeenCalled();
    expect(onUndone).not.toHaveBeenCalled();
    await runQueuedUndoSend(options);
    expect(onUndone).toHaveBeenCalledOnce();
  }
);

const cancelledWithoutDraft = [
  'Send cancelled',
  { subtext: 'Your draft is in Drafts' },
] as const;

it('says the send was cancelled when the service cancelled it but the draft was not restored here', async () => {
  const restore = new Error('This draft session is no longer active');
  mocks.confirm.mockRejectedValueOnce(new EmailSendDraftNotRestored(restore));
  await runQueuedUndoSend(options);
  expect(mocks.failure).not.toHaveBeenCalled();
  expect(mocks.success).toHaveBeenCalledWith(...cancelledWithoutDraft);
  expect(mocks.setAttr).toHaveBeenCalledWith('email_send.undo.step', 'restore');
  // Nothing was restored, so no composer opens on a draft it cannot load.
  expect(onUndone).not.toHaveBeenCalled();
  // The send stays cancelled: a late click does not cancel it again.
  await runQueuedUndoSend(options);
  expect(mocks.confirm).toHaveBeenCalledOnce();
});

it('says the send was cancelled when reopening the draft throws a non-Error after the cancellation', async () => {
  // What Solid throws when a closed composer's <Show> accessor is read.
  onUndone.mockRejectedValueOnce('Stale read from <Show>.');
  await runQueuedUndoSend(options);
  expect(mocks.failure).not.toHaveBeenCalled();
  expect(mocks.success).toHaveBeenCalledWith(...cancelledWithoutDraft);
  expect(mocks.error).toHaveBeenCalledWith(
    new Error('Undo send failed at reopen: string thrown'),
    { 'email_send.undo.step': 'reopen', 'email_send.undo.thrown': 'string' }
  );
});

it('says an unscheduled legacy send was cancelled when reopening its draft fails', async () => {
  const legacy = { draftId: 'draft', linkId: undefined, onUndone };
  onUndone.mockRejectedValueOnce(new Error('composer unavailable'));
  await runUndoSend(legacy);
  expect(mocks.unschedule).toHaveBeenCalledOnce();
  expect(mocks.failure).not.toHaveBeenCalled();
  expect(mocks.success).toHaveBeenCalledWith(...cancelledWithoutDraft);
});
