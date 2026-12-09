import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  type DraftLifecycleChange,
  subscribeToDraftLifecycleChanges,
} from './draft-lifecycle-events';
import type { createEmailSendDispatcher } from './email-send-dispatcher';
import { setEmailOutboxSession } from './outbox-session';
import { useQueuedEmailSends } from './queued-sends';
import type { EmailSendIntent } from './send-intent';

type DispatcherOptions = Parameters<typeof createEmailSendDispatcher>[0];

const mocks = vi.hoisted(() => {
  let release = () => {};
  return {
    read: vi.fn(),
    replay: vi.fn(async () => {}),
    dispatcher: vi.fn((_options: DispatcherOptions) => ({ dispose() {} })),
    reloadApp: vi.fn(),
    invalidateQueries: vi.fn(async () => {}),
    flush: vi.fn(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        })
    ),
    release: () => release(),
    // Whether this page's draft session already ended outside it.
    sessionEnded: false,
  };
});
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { info: vi.fn(), warn: vi.fn() },
}));
vi.mock('@app/observability/reload', () => ({ reloadApp: mocks.reloadApp }));
vi.mock('../client', () => ({
  queryClient: { invalidateQueries: mocks.invalidateQueries },
  queryPersistence: { flush: mocks.flush },
}));
vi.mock('@service-storage/email-send', () => ({
  cancelEmailSend: vi.fn(),
  readEmailSendStatus: vi.fn(),
  submitEmailSend: vi.fn(),
}));
vi.mock('./email-send-dispatcher', () => ({
  createEmailSendDispatcher: mocks.dispatcher,
}));
vi.mock('./email-send-recovery', () => ({
  createEmailSendRecovery: () => ({ dispose() {} }),
}));
vi.mock('./local-drafts', () => ({
  emailStorageSession: async () => ({ accountId: 'owner', epoch: 'epoch' }),
  localDraftStore: {},
  watchEmailStorageEnded: (_accountId: string, ended: () => void) => {
    if (mocks.sessionEnded) ended();
    return () => {};
  },
}));
vi.mock('./server-sends', () => ({ setServerSendSession: vi.fn() }));
vi.mock('./undo-intents', () => ({ replayEmailUndos: mocks.replay }));
vi.mock('./send-queue', () => ({
  readEmailSendIntents: mocks.read,
  watchEmailSends: () => () => {},
}));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.sessionEnded = false;
  vi.stubGlobal('window', { addEventListener() {}, removeEventListener() {} });
});
afterEach(() => {
  setEmailOutboxSession(undefined);
  vi.unstubAllGlobals();
});

it('has the outbox ready for the first compose after sign-in', async () => {
  mocks.read.mockResolvedValue([]);
  setEmailOutboxSession('owner');
  await vi.waitFor(() => expect(mocks.dispatcher).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve, 0));
  let dispose = () => {};
  const compose = createRoot((cleanup) => {
    dispose = cleanup;
    return useQueuedEmailSends();
  });
  try {
    expect(compose.ready()).toBe(true);
  } finally {
    dispose();
  }
});

it('restores the threads of an Undo a closed tab left, for the account that signed in', async () => {
  mocks.read.mockResolvedValue([]);
  setEmailOutboxSession('owner');
  await vi.waitFor(() => expect(mocks.replay).toHaveBeenCalledWith('owner'));
});

it('persists the signed-in identity before reloading a page whose draft session ended', async () => {
  mocks.read.mockResolvedValue([]);
  mocks.sessionEnded = true;
  setEmailOutboxSession('owner');
  await Promise.resolve();
  expect(mocks.flush).toHaveBeenCalledOnce();
  expect(mocks.reloadApp).not.toHaveBeenCalled();
  mocks.release();
  await vi.waitFor(() =>
    expect(mocks.reloadApp).toHaveBeenCalledWith('logout')
  );
});

it('tells other surfaces the draft a delivered send went out as', async () => {
  mocks.read.mockResolvedValue([]);
  setEmailOutboxSession('owner');
  await vi.waitFor(() => expect(mocks.dispatcher).toHaveBeenCalled());
  const [options] = mocks.dispatcher.mock.calls[0];
  const send: EmailSendIntent = {
    uuid: 'attempt',
    dispatchVersion: 2,
    phase: 'committed',
    locallyCancelled: false,
    metadata: {
      kind: 'email-send-v1',
      payload: {
        input: {
          attempt: { attemptId: 'attempt', linkId: 'inbox' },
          message: { draftId: 'draft-1', subject: 'Re: renewal' },
          attachmentIds: [],
          forwardedAttachmentIds: [],
        },
        draft: {
          draftId: 'draft-1',
          threadDbId: 'thread',
          subject: 'Re: renewal',
          senderEmail: 'owner@example.invalid',
          senderLinkId: 'inbox',
          optimisticBodyHtml: null,
        },
      },
    },
  };
  const heard: DraftLifecycleChange[] = [];
  const stop = subscribeToDraftLifecycleChanges((change) => heard.push(change));
  try {
    options.sent?.(send, {
      attemptId: 'attempt',
      status: 'SENT',
      sendTime: '2026-10-20T20:00:00Z',
      threadId: 'thread',
      message: null,
    });
  } finally {
    stop();
  }

  expect(heard).toMatchObject([
    { draftId: 'draft-1', inboxId: 'inbox', sent: true },
  ]);
  expect(mocks.invalidateQueries).toHaveBeenCalledWith({
    queryKey: ['email', 'recipientScores'],
  });
});
