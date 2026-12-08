import {
  noteQueuedSends,
  resetDepartedSends,
} from '@queries/email/departed-sends';
import type { EmailSendIntent } from '@queries/email/send-queue';
import {
  refreshServerEmailSends,
  type ServerEmailSend,
  serverEmailSends,
  serverEmailSendsError,
  setServerSendSession,
} from '@queries/email/server-sends';
import { readPendingEmailSends } from '@service-storage/email-send';
import type {
  EmailMessageOperationIssue,
  EmailSendAttemptFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { batch, type ComponentProps, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import { QueuedSendStatus } from './queued-send-status';

const mocks = vi.hoisted(() => ({
  intents: [] as EmailSendIntent[],
  readIntents: undefined as (() => EmailSendIntent[]) | undefined,
  refresh: vi.fn(async () => {}),
  cancel: vi.fn(async () => {}),
  restore: vi.fn(async () => {}),
  recover: vi.fn(async () => {}),
}));
vi.mock('@queries/email/draft-queue', () => ({ draftQueueActive: () => true }));
vi.mock('@queries/email/queued-sends', () => ({
  useQueuedEmailSends: () => ({
    intents: () => mocks.readIntents?.() ?? mocks.intents,
    refresh: mocks.refresh,
  }),
}));
vi.mock('@service-storage/email-send', () => ({
  cancelEmailSend: vi.fn(),
  readPendingEmailSends: vi.fn(),
}));
vi.mock('@queries/email/send-queue', () => ({
  cancelEmailSendQueued: mocks.cancel,
  restoreCancelledEmailSend: mocks.restore,
  recoverEmailSendIntent: mocks.recover,
  settledSendAttempt: (intent: EmailSendIntent) =>
    intent.response?.sendEmailMessage?.attempt,
  emailSendLocked: () => true,
  readEmailSendIntents: async () => [],
  watchEmailSends: () => () => {},
}));
vi.mock('@ui', () => ({
  Button: (props: ComponentProps<'button'>) => <button {...props} />,
}));
afterEach(() => {
  cleanup();
  setServerSendSession(undefined);
  resetDepartedSends();
});
beforeEach(() => {
  vi.clearAllMocks();
  mocks.readIntents = undefined;
});

function showStatus(
  status: 'ACCEPTED' | 'FAILED' | 'DELIVERY_UNCONFIRMED',
  options: Parameters<typeof queuedIntent>[1] = {}
) {
  mocks.intents = [queuedIntent(status, options)];
  return render(() => <QueuedSendStatus />);
}

function queuedIntent(
  status: 'ACCEPTED' | 'FAILED' | 'DELIVERY_UNCONFIRMED',
  {
    cancellationPending = false,
    sendTime = null as string | null,
    failures = 0,
    issue = undefined as EmailMessageOperationIssue | undefined,
  } = {}
): EmailSendIntent {
  return {
    uuid: 'attempt',
    phase: cancellationPending ? 'pending' : 'committed',
    locallyCancelled: false,
    dispatchVersion: 2,
    cancellationRequested: cancellationPending,
    dispatch: { generation: 1, leaseUntil: 0, nextAttemptAt: 0, failures },
    metadata: {
      kind: 'email-send-v1',
      payload: {
        draft: {
          draftId: 'draft',
          threadDbId: 'thread',
          senderLinkId: 'inbox',
          senderEmail: 'sender@example.com',
          subject: 'Saved message',
          optimisticBodyHtml: null,
        },
        input: {
          attempt: { attemptId: 'attempt', linkId: 'inbox' },
          message: {
            draftId: 'draft',
            subject: 'Saved message',
            sendTime,
          },
          attachmentIds: [],
          forwardedAttachmentIds: [],
        },
      },
    },
    response: {
      sendEmailMessage: {
        attempt: {
          attemptId: 'attempt',
          status,
          sendTime: null,
          threadId: 'thread',
          message: issue ? failedMessage(issue) : null,
        },
      },
    },
  };
}

/** A failed attempt's message, as far as the row reads it. */
function failedMessage(issue: EmailMessageOperationIssue) {
  return {
    operationStatus: {
      state: 'CONFLICT',
      revision: '1',
      remoteVersion: null,
      issue,
    },
  } as EmailSendAttemptFieldsFragment['message'];
}

it('stays silent while an immediate send is accepted and delivering', () => {
  showStatus('ACCEPTED');
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();
});

it('keeps an accepted scheduled send cancellable until its send time', async () => {
  showStatus('ACCEPTED', { sendTime: '2026-10-23T09:00:00.000Z' });
  expect(screen.getByRole('status').textContent).toContain('Scheduled');
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  await waitFor(() => expect(mocks.cancel).toHaveBeenCalledOnce());
  expect(mocks.restore).not.toHaveBeenCalled();
});

it('stays silent while an Undo is confirming with the server', () => {
  showStatus('ACCEPTED', { cancellationPending: true });
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();
});

it('shows a cancellation that cannot reach the server', () => {
  showStatus('ACCEPTED', { cancellationPending: true, failures: 1 });
  expect(screen.getByRole('status').textContent).toBe('Cancellation pending');
  expect(
    screen.getByRole('button', { name: 'Cancel' }).hasAttribute('disabled')
  ).toBe(true);
  expect(mocks.cancel).not.toHaveBeenCalled();
});

it.each([
  ['DRAFT_CONFLICT', 'This draft changed in your mailbox'],
  ['SEND_REJECTED', 'Your mail provider rejected this send'],
  ['ACCESS_REVOKED', 'Access to this inbox has changed'],
  ['INVALID_CONTENT', 'Your mail provider could not save this draft'],
] as const)('says why a send failed (%s)', (issue, reason) => {
  showStatus('FAILED', { issue });
  expect(screen.getByRole('status').textContent).toContain(reason);
  expect(screen.getByRole('status').textContent).toContain('Cancel');
});

it('says a started send that cannot reach the server is waiting for a connection', () => {
  mocks.intents = [
    {
      ...queuedIntent('ACCEPTED'),
      phase: 'pending',
      submissionStarted: true,
      response: undefined,
      dispatch: {
        generation: 3,
        leaseUntil: 0,
        nextAttemptAt: 0,
        failures: 3,
        error: 'Waiting for a connection.',
      },
    },
  ];
  render(() => <QueuedSendStatus />);
  expect(screen.getByRole('status').textContent).toBe(
    'Waiting for a connection.'
  );
});

it('says why a send made on another device failed', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue({
    id: 'owner',
    pendingEmailSends: {
      nextCursor: null,
      attempts: [
        {
          linkId: 'inbox',
          attempt: {
            attemptId: 'elsewhere',
            status: 'FAILED' as const,
            message: failedMessage('DRAFT_CONFLICT'),
            threadId: 'thread',
            sendTime: null,
          },
        },
      ],
    },
  });
  mocks.intents = [];
  setServerSendSession('owner');
  render(() => <QueuedSendStatus />);
  expect((await screen.findByRole('status')).textContent).toContain(
    'This draft changed in your mailbox'
  );
});

it('explains a failure before delivery and offers cancellation for recovery', async () => {
  const [threadId, setThreadId] = createSignal('thread');
  mocks.intents = [queuedIntent('FAILED')];
  render(() => <QueuedSendStatus threadId={threadId()} />);
  expect(screen.getByRole('status').textContent).toContain(
    'Cancel to recover this draft'
  );
  setThreadId('another-thread');
  expect(screen.queryByRole('status')).toBeNull();
  setThreadId('thread');
  expect(screen.getByRole('status').textContent).toContain(
    'Cancel to recover this draft'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  await waitFor(() => expect(mocks.cancel).toHaveBeenCalledOnce());
  expect(mocks.restore).not.toHaveBeenCalled();
});

it('keeps uncertain delivery read-only and offers only status reconciliation', async () => {
  showStatus('DELIVERY_UNCONFIRMED');
  expect(screen.getByRole('status').textContent).toContain(
    'may already have been sent'
  );
  expect(screen.queryByRole('button', { name: 'Cancel' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Restore draft' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Check status' }));
  await waitFor(() => expect(mocks.refresh).toHaveBeenCalledWith());
  expect(mocks.cancel).not.toHaveBeenCalled();
  expect(mocks.restore).not.toHaveBeenCalled();
});

it('shows a status refresh error and permits checking again', async () => {
  mocks.recover.mockRejectedValueOnce(new Error('You are offline'));
  showStatus('DELIVERY_UNCONFIRMED');
  const checkStatus = screen.getByRole('button', { name: 'Check status' });
  fireEvent.click(checkStatus);
  await waitFor(() =>
    expect(screen.getByRole('alert').textContent).toBe('You are offline')
  );
  fireEvent.click(checkStatus);
  await waitFor(() => expect(mocks.recover).toHaveBeenCalledTimes(2));
  expect(screen.queryByRole('alert')).toBeNull();
  expect(mocks.cancel).not.toHaveBeenCalled();
});

/** An immediate send as the server lists it during its undo window. */
const LISTED_IN_UNDO_WINDOW = {
  linkId: 'inbox',
  attempt: {
    attemptId: 'attempt',
    status: 'ACCEPTED' as const,
    message: null,
    threadId: 'thread',
    sendTime: '2026-10-24T12:00:05.000Z',
  },
};
const UNCONFIRMED_AFTER_UNDO_WINDOW = {
  ...LISTED_IN_UNDO_WINDOW,
  attempt: {
    ...LISTED_IN_UNDO_WINDOW.attempt,
    status: 'DELIVERY_UNCONFIRMED' as const,
  },
};

function listing(...attempts: ServerEmailSend[]) {
  return { id: 'owner', pendingEmailSends: { nextCursor: null, attempts } };
}

/** Stands in for the shared send list, which notes each snapshot it reads. */
function queuedSends(...intents: EmailSendIntent[]) {
  const [local, setLocal] = createSignal(intents);
  mocks.readIntents = local;
  noteQueuedSends(intents.map((intent) => intent.uuid));
  return (next: EmailSendIntent[]) =>
    batch(() => {
      setLocal(next);
      noteQueuedSends(next.map((intent) => intent.uuid));
    });
}

it('rereads server sends when a send leaves this device, and never shows the sent message meanwhile', async () => {
  const reread =
    Promise.withResolvers<Awaited<ReturnType<typeof readPendingEmailSends>>>();
  vi.mocked(readPendingEmailSends)
    .mockResolvedValueOnce({
      id: 'owner',
      pendingEmailSends: {
        nextCursor: null,
        attempts: [LISTED_IN_UNDO_WINDOW],
      },
    })
    .mockReturnValueOnce(reread.promise);
  setServerSendSession('owner');
  await waitFor(() =>
    expect(serverEmailSends()).toEqual([LISTED_IN_UNDO_WINDOW])
  );
  const setLocal = queuedSends(queuedIntent('ACCEPTED'));
  render(() => <QueuedSendStatus />);
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  setLocal([]);
  await waitFor(() => expect(readPendingEmailSends).toHaveBeenCalledTimes(2));
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  reread.resolve({
    id: 'owner',
    pendingEmailSends: { nextCursor: null, attempts: [] },
  });
  await waitFor(() => expect(serverEmailSends()).toEqual([]));
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();
});

it('keeps a sent message hidden through a failed reread, and shows what a later read lists', async () => {
  vi.mocked(readPendingEmailSends)
    .mockResolvedValueOnce({
      id: 'owner',
      pendingEmailSends: {
        nextCursor: null,
        attempts: [LISTED_IN_UNDO_WINDOW],
      },
    })
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce({
      id: 'owner',
      pendingEmailSends: {
        nextCursor: null,
        attempts: [
          {
            ...LISTED_IN_UNDO_WINDOW,
            attempt: {
              ...LISTED_IN_UNDO_WINDOW.attempt,
              status: 'DELIVERY_UNCONFIRMED' as const,
            },
          },
        ],
      },
    });
  setServerSendSession('owner');
  await waitFor(() =>
    expect(serverEmailSends()).toEqual([LISTED_IN_UNDO_WINDOW])
  );
  const setLocal = queuedSends(queuedIntent('ACCEPTED'));
  render(() => <QueuedSendStatus />);

  setLocal([]);
  await waitFor(() => expect(readPendingEmailSends).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(serverEmailSendsError()).toBeDefined());
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  await refreshServerEmailSends();
  expect(
    (await screen.findByLabelText('Queued email sends')).textContent
  ).toContain('Delivery unconfirmed');
});

it('keeps a sent message hidden while being offline skips the reread', async () => {
  vi.mocked(readPendingEmailSends)
    .mockResolvedValueOnce(listing(LISTED_IN_UNDO_WINDOW))
    .mockResolvedValueOnce(listing(UNCONFIRMED_AFTER_UNDO_WINDOW));
  setServerSendSession('owner');
  await waitFor(() =>
    expect(serverEmailSends()).toEqual([LISTED_IN_UNDO_WINDOW])
  );
  const setLocal = queuedSends(queuedIntent('ACCEPTED'));
  render(() => <QueuedSendStatus />);
  const offline = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false);
  onTestFinished(() => offline.mockRestore());

  setLocal([]);
  await refreshServerEmailSends();
  expect(readPendingEmailSends).toHaveBeenCalledTimes(1);
  expect(serverEmailSendsError()).toBeUndefined();
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  offline.mockRestore();
  await refreshServerEmailSends();
  expect(
    (await screen.findByLabelText('Queued email sends')).textContent
  ).toContain('Delivery unconfirmed');
});

it('keeps a sent message hidden while a read from before it left lands, and shows it once a later read still lists it', async () => {
  const older =
    Promise.withResolvers<Awaited<ReturnType<typeof readPendingEmailSends>>>();
  const later =
    Promise.withResolvers<Awaited<ReturnType<typeof readPendingEmailSends>>>();
  vi.mocked(readPendingEmailSends)
    .mockResolvedValueOnce(listing(LISTED_IN_UNDO_WINDOW))
    .mockReturnValueOnce(older.promise)
    .mockReturnValueOnce(later.promise);
  setServerSendSession('owner');
  await waitFor(() =>
    expect(serverEmailSends()).toEqual([LISTED_IN_UNDO_WINDOW])
  );
  const setLocal = queuedSends(queuedIntent('ACCEPTED'));
  render(() => <QueuedSendStatus />);
  const poll = refreshServerEmailSends();
  await waitFor(() => expect(readPendingEmailSends).toHaveBeenCalledTimes(2));

  setLocal([]);
  older.resolve(listing(LISTED_IN_UNDO_WINDOW));
  await poll;
  await waitFor(() => expect(readPendingEmailSends).toHaveBeenCalledTimes(3));
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  later.resolve(listing(UNCONFIRMED_AFTER_UNDO_WINDOW));
  expect(
    (await screen.findByLabelText('Queued email sends')).textContent
  ).toContain('Delivery unconfirmed');
});

it('keeps a sent message hidden from a panel that reopens while the reread is out, and shows what that reread lists', async () => {
  const reread =
    Promise.withResolvers<Awaited<ReturnType<typeof readPendingEmailSends>>>();
  vi.mocked(readPendingEmailSends)
    .mockResolvedValueOnce(listing(LISTED_IN_UNDO_WINDOW))
    .mockReturnValueOnce(reread.promise);
  setServerSendSession('owner');
  await waitFor(() =>
    expect(serverEmailSends()).toEqual([LISTED_IN_UNDO_WINDOW])
  );
  const setLocal = queuedSends(queuedIntent('ACCEPTED'));
  const panel = render(() => <QueuedSendStatus />);

  setLocal([]);
  await waitFor(() => expect(readPendingEmailSends).toHaveBeenCalledTimes(2));
  panel.unmount();
  render(() => <QueuedSendStatus />);
  expect(screen.queryByLabelText('Queued email sends')).toBeNull();

  reread.resolve(listing(UNCONFIRMED_AFTER_UNDO_WINDOW));
  expect(
    (await screen.findByLabelText('Queued email sends')).textContent
  ).toContain('Delivery unconfirmed');
});
