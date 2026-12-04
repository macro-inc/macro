import { ThrownResultError } from '@core/util/result';
import { emailKeys } from '@queries/email/keys';
import type { ApiThread } from '@service-email/generated/schemas';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type {
  EmailDraftLifecycleSource,
  EmailDraftLifecycleState,
} from '../context/compose-capabilities';

const fetchThread = vi.hoisted(() => vi.fn());
vi.mock('@queries/email/thread', () => ({
  fetchFreshEmailThread: fetchThread,
}));
const refreshSession = vi.hoisted(() => vi.fn());
const recentSession = vi.hoisted(() => vi.fn());
const auth = vi.hoisted(() => ({ bearer: false }));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  get ENABLE_BEARER_TOKEN_AUTH() {
    return auth.bearer;
  },
}));
vi.mock('@core/auth/session-refresh', () => ({
  ensureFreshSession: recentSession,
  fetchToken: refreshSession,
}));
const readSentWorkingCopy = vi.hoisted(() => vi.fn());
vi.mock('@queries/email/send-queue', () => ({ readSentWorkingCopy }));
vi.mock('@macro-inc/observability', () => ({ Telemetry: { error: vi.fn() } }));
const bus = vi.hoisted(() => new Set<(message: unknown) => void>());
vi.mock('@core/cross-tab/cross-tab-bus', () => ({
  createCrossTabBus: () => ({
    publish: (message: unknown) => {
      for (const handler of bus) handler(message);
    },
    subscribe: (handler: (message: unknown) => void) => {
      bus.add(handler);
      return () => bus.delete(handler);
    },
  }),
}));

import {
  publishDraftLifecycleChange,
  publishDraftSent,
} from '@queries/email/draft-lifecycle-events';
import { emailDraftLifecycleSource } from './draft-lifecycle';

const identity = { draftId: 'draft', threadId: 'thread', inboxId: 'inbox' };
const queryKey = emailKeys.composeDraftState(identity).queryKey;
const clients: QueryClient[] = [];

function thread(scheduled: boolean): ApiThread {
  return {
    access_level: 'owner',
    created_at: '2026-09-21T00:00:00Z',
    updated_at: '2026-09-21T00:00:00Z',
    db_id: 'thread',
    link_id: 'inbox',
    inbox_visible: false,
    has_received_mail: false,
    is_read: true,
    messages: [
      {
        draft_generation: 0,
        attachments: [],
        attachments_draft: [],
        attachments_forwarded: [],
        to: [],
        cc: [],
        bcc: [],
        labels: [],
        created_at: '2026-09-21T00:00:00Z',
        updated_at: '2026-09-21T00:00:00Z',
        db_id: 'draft',
        thread_db_id: 'thread',
        link_id: 'inbox',
        has_attachments: false,
        is_draft: true,
        is_sent: false,
        is_read: true,
        is_starred: false,
        scheduled_send_time: scheduled ? '2026-12-01T12:00:00Z' : null,
      },
    ],
  };
}

function createClient() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Infinity } },
  });
  clients.push(client);
  return client;
}

function observe(client = createClient()) {
  const [current, setCurrent] = createSignal(identity);
  let lifecycle!: ReturnType<EmailDraftLifecycleSource['observe']>;
  function Probe() {
    lifecycle = emailDraftLifecycleSource.observe({
      draftId: () => current().draftId,
      threadId: () => current().threadId,
      inboxId: () => current().inboxId,
    });
    return null;
  }
  const { unmount } = render(() => (
    <QueryClientProvider client={client}>
      <Probe />
    </QueryClientProvider>
  ));
  return { lifecycle, client, setCurrent, unmount };
}

beforeEach(() => {
  auth.bearer = false;
  fetchThread.mockReset();
  refreshSession.mockReset();
  recentSession.mockReset();
  readSentWorkingCopy.mockReset();
  readSentWorkingCopy.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  for (const client of clients.splice(0)) client.clear();
  vi.restoreAllMocks();
});

it('reports the working copy a send from this browser carried', async () => {
  const sent = thread(false);
  sent.messages[0] = { ...sent.messages[0], is_draft: false, is_sent: true };
  fetchThread.mockResolvedValue(sent);
  readSentWorkingCopy.mockResolvedValue({ generation: 'copy', revision: 3 });
  const { lifecycle } = observe();

  await waitFor(() =>
    expect(lifecycle.state()).toMatchObject({
      type: 'sent',
      sentCopy: { generation: 'copy', revision: 3 },
    })
  );
  expect(readSentWorkingCopy).toHaveBeenCalledWith('draft');
});

it('still reports a sent draft when the send journal cannot be read', async () => {
  const sent = thread(false);
  sent.messages[0] = { ...sent.messages[0], is_draft: false, is_sent: true };
  fetchThread.mockResolvedValue(sent);
  readSentWorkingCopy.mockRejectedValue(new Error('Storage unavailable'));
  const { lifecycle } = observe();

  await waitFor(() => expect(lifecycle.state()?.type).toBe('sent'));
  expect(lifecycle.state()).not.toHaveProperty('sentCopy');
});

it('marks the draft unavailable when a valid session cannot read it on retry', async () => {
  const refused = new ThrownResultError([
    { code: 'UNAUTHORIZED', message: 'Unauthorized' },
  ]);
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(refused)
    .mockRejectedValueOnce(refused);
  refreshSession.mockResolvedValue(ok(undefined));
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  await expect(lifecycle.refresh()).resolves.toMatchObject({
    type: 'missing',
    ...identity,
  });
  expect(fetchThread).toHaveBeenCalledTimes(3);
  await waitFor(() => expect(lifecycle.state()?.type).toBe('missing'));
});

it('uses the fresh draft when the read succeeds after session confirmation', async () => {
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'UNAUTHORIZED', message: 'Unauthorized' }])
    )
    .mockResolvedValueOnce(thread(true));
  refreshSession.mockResolvedValue(ok(undefined));
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  await expect(lifecycle.refresh()).resolves.toMatchObject({
    type: 'scheduled',
    ...identity,
  });
  expect(fetchThread).toHaveBeenCalledTimes(3);
});

it('keeps the draft retryable when a recent session can no longer refresh', async () => {
  const rejected = new ThrownResultError([
    { code: 'UNAUTHORIZED', message: 'Unauthorized' },
  ]);
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(rejected)
    .mockRejectedValueOnce(rejected);
  recentSession.mockResolvedValue(ok(undefined));
  refreshSession.mockResolvedValue(err([{ code: 'UNAUTHORIZED' }]));
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  await expect(lifecycle.refresh()).rejects.toBe(rejected);
  expect(lifecycle.state()).toBeUndefined();
  expect(fetchThread).toHaveBeenCalledTimes(2);
});

it('keeps a bearer refusal retryable even when the cookie session is valid', async () => {
  auth.bearer = true;
  const refused = new ThrownResultError([
    { code: 'UNAUTHORIZED', message: 'Unauthorized' },
  ]);
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(refused)
    .mockRejectedValueOnce(refused);
  refreshSession.mockResolvedValue(ok(undefined));
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  await expect(lifecycle.refresh()).rejects.toBe(refused);
  expect(lifecycle.state()).toBeUndefined();
  expect(fetchThread).toHaveBeenCalledTimes(2);
  expect(refreshSession).not.toHaveBeenCalled();
});

it('still marks a missing thread unavailable with bearer authentication', async () => {
  auth.bearer = true;
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  await expect(lifecycle.refresh()).resolves.toMatchObject({
    type: 'missing',
    ...identity,
  });
});

it('reads its draft again when another surface deletes it, but not when its send is delivered', async () => {
  fetchThread.mockResolvedValue(thread(false));
  const { lifecycle } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));
  const reads = fetchThread.mock.calls.length;
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    publishDraftSent('draft', 'inbox');
    await vi.advanceTimersByTimeAsync(1_000);
    expect(fetchThread).toHaveBeenCalledTimes(reads);

    publishDraftLifecycleChange('draft', 'inbox');
    await vi.waitFor(() =>
      expect(fetchThread).toHaveBeenCalledTimes(reads + 1)
    );
  } finally {
    vi.useRealTimers();
  }
});

it('does not republish cached state when a strict refresh rejects', async () => {
  vi.spyOn(Date, 'now').mockReturnValue(1_800_000_000_000);
  const failure = new Error('Lifecycle unavailable');
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockRejectedValueOnce(failure)
    .mockResolvedValueOnce(thread(true));
  const { lifecycle, client } = observe();
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

  const notifications: VoidFunction[] = [];
  const queueNotification = vi
    .spyOn(globalThis, 'queueMicrotask')
    .mockImplementation((callback) => notifications.push(callback));
  const refreshing = lifecycle.refresh();
  expect(lifecycle.state()).toBeUndefined();
  await expect(refreshing).rejects.toBe(failure);
  // Check synchronously as an awaiting composer releases its mutation gate,
  // before Solid Query's error notification necessarily reaches its store.
  expect(lifecycle.state()).toBeUndefined();
  queueNotification.mockRestore();
  for (const notify of notifications) notify();
  await client.invalidateQueries({
    queryKey: emailKeys.composeDraftState._def,
  });
  await waitFor(() => expect(lifecycle.state()?.type).toBe('scheduled'));
});

it('keeps polling when a failed refresh invalidates an earlier terminal state', async () => {
  vi.useFakeTimers();
  try {
    const missing = thread(false);
    missing.messages = [];
    const failure = new Error('Lifecycle unavailable');
    fetchThread
      .mockResolvedValueOnce(missing)
      .mockRejectedValueOnce(failure)
      .mockResolvedValueOnce(thread(false));
    const { lifecycle } = observe();
    await vi.advanceTimersByTimeAsync(0);
    expect(lifecycle.state()?.type).toBe('missing');
    await expect(lifecycle.refresh()).rejects.toBe(failure);
    expect(lifecycle.state()).toBeUndefined();
    await vi.advanceTimersByTimeAsync(15_000);
    expect(fetchThread).toHaveBeenCalledTimes(3);
    expect(lifecycle.state()?.type).toBe('editing');
  } finally {
    vi.useRealTimers();
  }
});

it.each([true, false])(
  'starts an independent read after a schedule change (scheduled: %s)',
  async (scheduled) => {
    const oldRead = Promise.withResolvers<ApiThread>();
    const freshRead = Promise.withResolvers<ApiThread>();
    fetchThread
      .mockReturnValueOnce(oldRead.promise)
      .mockReturnValueOnce(freshRead.promise);
    const { lifecycle, client } = observe();
    await waitFor(() => expect(fetchThread).toHaveBeenCalledOnce());

    const refreshing = lifecycle.refresh();
    // A hung initial read must not hold the authoritative read hostage.
    await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(2));
    expect(lifecycle.state()).toBeUndefined();
    freshRead.resolve(thread(scheduled));
    await refreshing;
    const expected = scheduled ? 'scheduled' : 'editing';
    await waitFor(() => expect(lifecycle.state()?.type).toBe(expected));
    oldRead.resolve(thread(!scheduled));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(lifecycle.state()?.type).toBe(expected);
    expect(
      client
        .getQueriesData<{ state: EmailDraftLifecycleState }>({ queryKey })
        .map(([, observation]) => observation?.state.type)
    ).toEqual([expected]);
  }
);

it('ignores a cached sent state while a remounted draft awaits its fresh read', async () => {
  const sent = thread(false);
  sent.messages[0].is_sent = true;
  const freshRead = Promise.withResolvers<ApiThread>();
  fetchThread
    .mockResolvedValueOnce(sent)
    .mockReturnValueOnce(freshRead.promise);
  const previous = observe();
  await waitFor(() => expect(previous.lifecycle.state()?.type).toBe('sent'));
  previous.unmount();
  const { lifecycle } = observe(previous.client);
  await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(2));
  expect(lifecycle.state()).toBeUndefined();
  freshRead.resolve(thread(false));
  await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));
});

it('keeps simultaneous observers from cancelling each other or replaying cached editing', async () => {
  const firstRead = Promise.withResolvers<ApiThread>();
  const secondRead = Promise.withResolvers<ApiThread>();
  fetchThread
    .mockResolvedValueOnce(thread(false))
    .mockResolvedValueOnce(thread(false))
    .mockReturnValueOnce(firstRead.promise)
    .mockReturnValueOnce(secondRead.promise);
  const first = observe();
  await waitFor(() => expect(first.lifecycle.state()?.type).toBe('editing'));
  const second = observe(first.client);
  await waitFor(() => expect(second.lifecycle.state()?.type).toBe('editing'));

  let firstFinished = false;
  async function refreshFirst() {
    const state = await first.lifecycle.refresh();
    firstFinished = true;
    return state;
  }
  const firstRefresh = refreshFirst();
  await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(3));
  const secondRefresh = second.lifecycle.refresh();
  await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(4));
  expect(firstFinished).toBe(false);
  expect(first.lifecycle.state()).toBeUndefined();
  expect(second.lifecycle.state()).toBeUndefined();

  secondRead.resolve(thread(true));
  expect((await secondRefresh)?.type).toBe('scheduled');
  await waitFor(() => expect(second.lifecycle.state()?.type).toBe('scheduled'));
  expect(firstFinished).toBe(false);
  expect(first.lifecycle.state()).toBeUndefined();

  firstRead.resolve(thread(true));
  expect((await firstRefresh)?.type).toBe('scheduled');
  await waitFor(() => expect(first.lifecycle.state()?.type).toBe('scheduled'));
});

it.each(['scheduled', 'sent'] as const)(
  'does not reuse a pending %s read from a previous mount',
  async (oldState) => {
    const oldRead = Promise.withResolvers<ApiThread>();
    const freshRead = Promise.withResolvers<ApiThread>();
    fetchThread
      .mockReturnValueOnce(oldRead.promise)
      .mockReturnValueOnce(freshRead.promise);
    const previous = observe();
    await waitFor(() => expect(fetchThread).toHaveBeenCalledOnce());
    previous.unmount();

    const { lifecycle } = observe(previous.client);
    await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(2));
    expect(lifecycle.state()).toBeUndefined();
    freshRead.resolve(thread(false));
    await waitFor(() => expect(lifecycle.state()?.type).toBe('editing'));

    const staleThread = thread(oldState === 'scheduled');
    staleThread.messages[0].is_sent = oldState === 'sent';
    oldRead.resolve(staleThread);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(lifecycle.state()?.type).toBe('editing');
  }
);

it('refetches every scoped observer through the websocket lifecycle prefix', async () => {
  fetchThread.mockResolvedValue(thread(false));
  const first = observe();
  await waitFor(() => expect(first.lifecycle.state()?.type).toBe('editing'));
  const second = observe(first.client);
  await waitFor(() => expect(second.lifecycle.state()?.type).toBe('editing'));
  expect(fetchThread).toHaveBeenCalledTimes(2);
  const queries = first.client.getQueryCache().findAll({ queryKey });
  expect(queries).toHaveLength(2);
  for (const query of queries) {
    expect(query.queryKey.slice(0, -1)).toEqual(queryKey);
  }

  fetchThread.mockResolvedValue(thread(true));
  await first.client.invalidateQueries({
    queryKey: emailKeys.composeDraftState._def,
  });
  expect(fetchThread).toHaveBeenCalledTimes(4);
  await waitFor(() => {
    expect(first.lifecycle.state()?.type).toBe('scheduled');
    expect(second.lifecycle.state()?.type).toBe('scheduled');
  });
});

it('does not let an old identity refresh hide the migrated draft', async () => {
  const initial = Promise.withResolvers<ApiThread>();
  const refreshingOldIdentity = Promise.withResolvers<ApiThread>();
  const movedIdentity = {
    draftId: 'moved',
    threadId: 'moved-thread',
    inboxId: 'other',
  };
  const movedThread = thread(false);
  movedThread.db_id = movedIdentity.threadId;
  movedThread.link_id = movedIdentity.inboxId;
  movedThread.messages = movedThread.messages.map((message) => ({
    ...message,
    db_id: movedIdentity.draftId,
    thread_db_id: movedIdentity.threadId,
    link_id: movedIdentity.inboxId,
  }));
  fetchThread
    .mockReturnValueOnce(initial.promise)
    .mockReturnValueOnce(refreshingOldIdentity.promise)
    .mockResolvedValueOnce(movedThread);
  const { lifecycle, setCurrent } = observe();
  await waitFor(() => expect(fetchThread).toHaveBeenCalledOnce());
  const refreshing = lifecycle.refresh();
  await waitFor(() => expect(fetchThread).toHaveBeenCalledTimes(2));
  setCurrent(movedIdentity);
  await waitFor(() =>
    expect(lifecycle.state()).toMatchObject({
      ...movedIdentity,
      type: 'editing',
    })
  );
  initial.resolve(thread(true));
  refreshingOldIdentity.resolve(thread(true));
  expect(await refreshing).toBeUndefined();
  expect(lifecycle.state()).toMatchObject({
    ...movedIdentity,
    type: 'editing',
  });
});
