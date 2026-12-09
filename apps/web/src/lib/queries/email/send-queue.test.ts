import { beforeEach, expect, it, vi } from 'vitest';
import type { GraphqlSaveEmailDraftArgs } from './graphql/draft';
import {
  cancelEmailSendAndConfirm,
  cancelEmailSendQueued,
  EmailSendCancellationPending,
  EmailSendDraftNotRestored,
  type EmailSendIntent,
  emailSendLocked,
  readEmailSendIntents,
  recoverEmailSendIntent,
  restoreCancelledEmailSend,
  retireEmailSendIntent,
  sendEmailQueued,
} from './send-queue';

const mocks = vi.hoisted(() => ({
  read: vi.fn(),
  persist: vi.fn(),
  local: vi.fn(),
  capture: vi.fn(),
  restore: vi.fn(),
  retire: vi.fn(),
  claim: vi.fn(),
  remove: vi.fn(),
  check: vi.fn(),
  takeCancellationReceipt: vi.fn(),
  publish: vi.fn(),
  status: vi.fn(),
  save: vi.fn(),
  track: vi.fn(),
}));
vi.mock('@app/lib/analytics', () => ({ analytics: { track: mocks.track } }));
vi.mock('@service-storage/email-send', () => ({
  readEmailSendStatus: mocks.status,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: () => {
    throw new Error('Cache unavailable');
  },
  getGraphqlSoupClient: () => {
    throw new Error('Cache unavailable');
  },
}));
vi.mock('./local-drafts', () => ({
  readLocalEmailSends: mocks.read,
  persistLocalEmailSend: mocks.persist,
  readLocalDraft: mocks.local,
  removeLocalEmailSend: mocks.remove,
  watchLocalEmailSends: vi.fn(() => () => {}),
  emailStorageSession: async () => ({ accountId: 'owner', epoch: 'session' }),
  localDraftStore: {
    restoreSend: mocks.claim,
    removeSend: mocks.remove,
    requestSendCheck: mocks.check,
    takeCancellationReceipt: mocks.takeCancellationReceipt,
  },
}));
vi.mock('./draft-queue', () => ({ saveEmailDraftQueued: mocks.save }));
vi.mock('./draft-lifecycle-events', () => ({
  publishDraftRestoration: mocks.publish,
}));
vi.mock('./send-draft-lifecycle', () => ({
  captureSendWorkingCopy: mocks.capture,
  restoreSendWorkingCopy: mocks.restore,
  retireSendWorkingCopy: mocks.retire,
}));
const draft: GraphqlSaveEmailDraftArgs = {
  draftId: '00000000-0000-4000-8000-000000000001',
  threadDbId: '00000000-0000-4000-8000-000000000002',
  senderLinkId: '00000000-0000-4000-8000-000000000003',
  senderEmail: 'alias@example.invalid',
  subject: 'Approved',
  to: [{ email: 'recipient@example.invalid' }],
  bodyText: 'Approved body',
  bodyHtml: 'QXBwcm92ZWQ=',
  optimisticBodyHtml: 'Approved',
  draftGeneration: 2,
};
const args = () => ({
  draft: structuredClone(draft),
  attachmentIds: ['uploaded'],
  forwardedAttachmentIds: ['native'],
});
const persisted = () => mocks.persist.mock.calls[0][0] as EmailSendIntent;
beforeEach(() => {
  vi.clearAllMocks();
  mocks.read.mockResolvedValue([]);
  mocks.local.mockResolvedValue(undefined);
  mocks.capture.mockResolvedValue(undefined);
  mocks.persist.mockImplementation(async (row) => row);
  mocks.claim.mockResolvedValue(undefined);
  mocks.takeCancellationReceipt.mockResolvedValue(false);
  mocks.restore.mockImplementation(async (row) => ({
    ...row,
    restorationVersion: {
      key: row.draftId,
      generation: 'restored',
      revision: 1,
    },
  }));
});
it('persists approval without contacting the network or normalized cache', async () => {
  const result = await sendEmailQueued({
    ...args(),
    signatureHtml: '<p>Signature</p>',
    draft: { ...draft, sendTime: '2030-01-01T12:00:00Z' },
  });
  expect(mocks.persist).toHaveBeenCalledWith(
    expect.objectContaining({ dispatchVersion: 2, phase: 'pending' }),
    true
  );
  expect(persisted().metadata.payload.input).toMatchObject({
    attempt: { attemptId: result.sendAttemptId, linkId: draft.senderLinkId },
    message: {
      draftId: draft.draftId,
      draftGeneration: 2,
      senderEmail: draft.senderEmail,
      sendTime: '2030-01-01T12:00:00Z',
    },
    attachmentIds: ['uploaded'],
    forwardedAttachmentIds: ['native'],
    signatureHtml: '<p>Signature</p>',
  });
  expect(mocks.status).not.toHaveBeenCalled();
  expect(result.persistence).toBe('queued');
});
it('counts each accepted send once for product analytics', async () => {
  await sendEmailQueued(args());
  await sendEmailQueued({
    ...args(),
    draft: {
      ...draft,
      draftId: '00000000-0000-4000-8000-000000000004',
      replyingToId: '00000000-0000-4000-8000-000000000005',
    },
  });
  expect(mocks.track.mock.calls).toEqual([
    ['email_message_sent', { isReply: false }],
    ['email_message_sent', { isReply: true }],
  ]);
});
it('does not count a send the queue refused', async () => {
  mocks.persist.mockRejectedValueOnce(
    new DOMException('Full', 'QuotaExceededError')
  );
  await expect(sendEmailQueued(args())).rejects.toThrow('Full');
  await sendEmailQueued(args());
  mocks.read.mockResolvedValue([mocks.persist.mock.lastCall?.[0]]);
  await expect(sendEmailQueued(args())).rejects.toThrow('already queued');
  expect(mocks.track).toHaveBeenCalledOnce();
});
it('freezes the exact input before any asynchronous storage read', async () => {
  const pending = Promise.withResolvers<EmailSendIntent[]>();
  mocks.read.mockReturnValueOnce(pending.promise);
  const input = args();
  const send = sendEmailQueued(input);
  input.draft.subject = 'Later edit';
  input.attachmentIds.push('later attachment');
  pending.resolve([]);
  await send;
  expect(persisted().metadata.payload.input.message.subject).toBe('Approved');
  expect(persisted().metadata.payload.input.attachmentIds).toEqual([
    'uploaded',
  ]);
});
it('does not claim success when local durable storage rejects the write', async () => {
  mocks.persist.mockRejectedValueOnce(
    new DOMException('Full', 'QuotaExceededError')
  );
  await expect(sendEmailQueued(args())).rejects.toThrow('Full');
  expect(mocks.status).not.toHaveBeenCalled();
});
it('resolves server aliases while reserving the captured working-copy revision', async () => {
  mocks.local.mockResolvedValue({
    serverDraftId: 'server',
    serverThreadId: 'thread',
  });
  mocks.capture.mockResolvedValue({
    key: draft.draftId,
    generation: 'g',
    revision: 5,
    attachments: [],
  });
  await sendEmailQueued({
    ...args(),
    expectedLocalVersion: { generation: 'g', revision: 5 },
  });
  expect(persisted().metadata.payload.input.message.draftId).toBe('server');
  expect(mocks.capture).toHaveBeenCalledWith(
    draft.draftId,
    ['uploaded'],
    ['native'],
    { generation: 'g', revision: 5 }
  );
});
it('blocks a second attempt for a draft whose first send is unresolved', async () => {
  await sendEmailQueued(args());
  const first = persisted();
  mocks.read.mockResolvedValue([first]);
  mocks.persist.mockClear();
  await expect(sendEmailQueued(args())).rejects.toThrow('already queued');
  expect(mocks.persist).not.toHaveBeenCalled();
});
it('persists cancellation without deciding an attempted send is cancelled', async () => {
  await sendEmailQueued(args());
  const row = persisted();
  mocks.persist.mockClear();
  const cancelled = await cancelEmailSendQueued({
    ...row,
    submissionStarted: true,
  });
  expect(cancelled.cancellationRequested).toBe(true);
  expect(emailSendLocked(cancelled)).toBe(true);
  expect(mocks.status).not.toHaveBeenCalled();
});
it.each(['SENDING', 'SENT', 'DELIVERY_UNCONFIRMED'] as const)(
  'refuses to unlock %s',
  async (status) => {
    await sendEmailQueued(args());
    const row = persisted();
    row.response = {
      sendEmailMessage: {
        attempt: {
          attemptId: row.uuid,
          status,
          message: null,
          threadId: null,
          sendTime: null,
        },
      },
    };
    await expect(cancelEmailSendQueued(row)).rejects.toThrow();
    mocks.claim.mockRejectedValueOnce(new Error('Confirm cancellation'));
    await expect(restoreCancelledEmailSend(row)).rejects.toThrow(
      'Confirm cancellation'
    );
    expect(mocks.restore).not.toHaveBeenCalled();
  }
);
it('manual reconciliation wakes the existing attempt without bypassing its lease', async () => {
  await sendEmailQueued(args());
  const row = persisted();
  await recoverEmailSendIntent(row);
  expect(mocks.check).toHaveBeenCalledWith(expect.anything(), row.uuid);
  expect(mocks.status).not.toHaveBeenCalled();
});
it('restores a confirmed cancellation durably without needing a cache write', async () => {
  await sendEmailQueued(args());
  const row = {
    ...persisted(),
    cancellationRequested: true,
    locallyCancelled: true,
  };
  mocks.read.mockResolvedValue([row]);
  mocks.claim.mockResolvedValueOnce({
    intent: row,
    draft: {
      draftId: draft.draftId,
      threadId: draft.threadDbId,
      content: {},
      inboxId: draft.senderLinkId,
    },
  });
  await restoreCancelledEmailSend(row);
  expect(mocks.claim).toHaveBeenCalledWith(expect.anything(), row.uuid);
  expect(mocks.restore).not.toHaveBeenCalled();
  expect(mocks.publish).toHaveBeenCalled();
  expect(mocks.save).not.toHaveBeenCalled();
});
it('a stale observer cannot retire accepted delivery authority', async () => {
  await sendEmailQueued(args());
  const row = persisted();
  mocks.read.mockResolvedValue([row]);
  expect(await retireEmailSendIntent(row)).toBe(false);
  expect(mocks.remove).not.toHaveBeenCalled();
});
it('preserves malformed durable entries for recovery instead of treating the queue as empty', async () => {
  mocks.read.mockResolvedValue([{ uuid: 'damaged' }]);
  expect(await readEmailSendIntents()).toEqual([]);
  expect(mocks.remove).not.toHaveBeenCalled();
});

it('keeps scheduled cancellation pending until authoritative confirmation', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), submissionStarted: true };
    row.metadata.requiresServerConfirmation = true;
    mocks.read.mockResolvedValue([row]);
    let completed = false;
    const cancellation = cancelEmailSendAndConfirm(row).then(() => {
      completed = true;
    });
    await vi.advanceTimersByTimeAsync(500);
    expect(completed).toBe(false);
    expect(mocks.claim).not.toHaveBeenCalled();
    mocks.read.mockResolvedValue([
      {
        ...row,
        response: {
          cancelEmailSend: {
            attempt: {
              attemptId: row.uuid,
              status: 'CANCELLED',
              message: null,
              threadId: null,
              sendTime: null,
            },
          },
        },
      },
    ]);
    await vi.advanceTimersByTimeAsync(250);
    await cancellation;
    expect(completed).toBe(true);
    expect(mocks.claim).toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});

it('confirms Undo from the receipt after recovery removes the send', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), accountId: 'owner', submissionStarted: true };
    mocks.takeCancellationReceipt.mockResolvedValueOnce(true);

    const confirmed = expect(
      cancelEmailSendAndConfirm(row)
    ).resolves.toBeUndefined();
    await vi.advanceTimersByTimeAsync(250);
    await confirmed;

    expect(mocks.takeCancellationReceipt).toHaveBeenCalledWith(
      { accountId: 'owner', epoch: 'session' },
      row.uuid
    );
    expect(mocks.status).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});

it('keeps checking the service when a missing send has no cancellation receipt', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), submissionStarted: true };
    mocks.status
      .mockRejectedValueOnce(new Error('Status unavailable'))
      .mockResolvedValueOnce({ status: 'CANCELLED' });
    const confirmed = expect(
      cancelEmailSendAndConfirm(row)
    ).resolves.toBeUndefined();
    await vi.advanceTimersByTimeAsync(500);
    await confirmed;
    expect(mocks.status).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});

it('waits out an unreadable journal once the cancellation is requested, then says it is pending', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), submissionStarted: true };
    mocks.read.mockRejectedValue(new Error('Journal unavailable'));
    const pending = expect(
      cancelEmailSendAndConfirm(row)
    ).rejects.toBeInstanceOf(EmailSendCancellationPending);
    await vi.advanceTimersByTimeAsync(16_000);
    await pending;
    expect(mocks.claim).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});

it('restores the draft once a failed journal read is followed by the confirmed cancellation', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), submissionStarted: true };
    row.metadata.requiresServerConfirmation = true;
    mocks.read
      .mockRejectedValueOnce(new Error('Journal unavailable'))
      .mockResolvedValue([
        {
          ...row,
          response: {
            cancelEmailSend: {
              attempt: {
                attemptId: row.uuid,
                status: 'CANCELLED',
                message: null,
                threadId: null,
                sendTime: null,
              },
            },
          },
        },
      ]);
    const confirmed = expect(
      cancelEmailSendAndConfirm(row)
    ).resolves.toBeUndefined();
    await vi.advanceTimersByTimeAsync(500);
    await confirmed;
    expect(mocks.claim).toHaveBeenCalledOnce();
  } finally {
    vi.useRealTimers();
  }
});

it('tells a failed draft restore apart from a failed cancellation', async () => {
  await sendEmailQueued(args());
  const row = {
    ...persisted(),
    response: {
      cancelEmailSend: {
        attempt: {
          attemptId: persisted().uuid,
          status: 'CANCELLED' as const,
          message: null,
          threadId: null,
          sendTime: null,
        },
      },
    },
  };
  const restore = new Error('This draft session is no longer active');
  mocks.claim.mockRejectedValueOnce(restore);
  const refused = cancelEmailSendAndConfirm(row);
  await expect(refused).rejects.toBeInstanceOf(EmailSendDraftNotRestored);
  await expect(refused).rejects.toMatchObject({ cause: restore });
});

it('can confirm with the service when local storage cannot consume a receipt', async () => {
  vi.useFakeTimers();
  try {
    await sendEmailQueued(args());
    const row = { ...persisted(), submissionStarted: true };
    mocks.takeCancellationReceipt.mockRejectedValueOnce(
      new Error('Journal unavailable')
    );
    mocks.status.mockResolvedValueOnce({ status: 'CANCELLED' });

    const confirmed = expect(
      cancelEmailSendAndConfirm(row)
    ).resolves.toBeUndefined();
    await vi.advanceTimersByTimeAsync(250);
    await confirmed;
    expect(mocks.status).toHaveBeenCalledOnce();
  } finally {
    vi.useRealTimers();
  }
});
