import { afterEach, describe, expect, it, vi } from 'vitest';

const operationMocks = vi.hoisted(() => ({
  cancelQueries: vi.fn(async () => {}),
  fetchAndCacheThread: vi.fn(),
  fetchQuery: vi.fn(),
  getQueriesData: vi.fn(() => []),
  getQueryData: vi.fn(),
  invalidateQueries: vi.fn(async () => {}),
  setQueryData: vi.fn(),
  searchDrop:
    vi.fn<
      (
        ids: Set<string>,
        matches: (item: { type: string }, id: string) => boolean
      ) => void
    >(),
  stopSearchDrop: vi.fn(),
  searchRestore: vi.fn(),
  searchRefresh: vi.fn(),
  /** Whether the cache queues writes in order; without it they are sent
   * side by side and a later write must wait for the earlier answers. */
  queues: true,
  restoreRefused: undefined as (() => void) | undefined,
  /** What happened to the Undo kept on the device, in order. */
  undoIntent: [] as string[],
  setMailboxState:
    vi.fn<
      (input: {
        threadId: string;
        field: 'TRASHED';
        value: boolean;
      }) => Promise<void>
    >(),
}));

// utils.ts transitively imports websocket clients that would otherwise open
// real sockets at module scope under jsdom.
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: {
    alert: vi.fn(),
    dismiss: vi.fn(),
    failure: vi.fn(),
    success: vi.fn(),
  },
}));
vi.mock('@queries/client', () => ({
  queryClient: {
    cancelQueries: operationMocks.cancelQueries,
    fetchQuery: operationMocks.fetchQuery,
    getQueriesData: operationMocks.getQueriesData,
    getQueryData: operationMocks.getQueryData,
    invalidateQueries: operationMocks.invalidateQueries,
    setQueryData: operationMocks.setQueryData,
  },
}));
vi.mock('@queries/email/mailbox-state', () => ({
  emailFolderWritesQueued: () => operationMocks.queues,
  emailTrashRestorePoint: () => ({ threads: new Map(), trashes: [] }),
  showEmailUndo: () => () => {},
  // The cache queues every request as it is made, so dispatch is immediate.
  setEmailMailboxFolderStates: (
    ids: string[],
    field: 'TRASHED',
    value: boolean,
    options?: {
      onDispatched?: () => void;
      onRestoreRefused?: () => void;
      restorePoint?: {
        trashes: {
          write: { transactionId: () => string | undefined };
          threadIds: string[];
        }[];
      };
    }
  ) => {
    // A Trash the queue takes has its transaction from then on.
    const transaction = operationMocks.queues ? 'queued' : undefined;
    if (value)
      options?.restorePoint?.trashes.push({
        write: { transactionId: () => transaction },
        threadIds: ids,
      });
    const settled = Promise.allSettled(
      ids.map((threadId) =>
        operationMocks.setMailboxState({ threadId, field, value })
      )
    );
    if (operationMocks.queues) options?.onDispatched?.();
    if (!value) operationMocks.restoreRefused = options?.onRestoreRefused;
    return settled;
  },
}));
vi.mock('@queries/email/undo-intents', () => ({
  rememberEmailUndo: () => {
    operationMocks.undoIntent.push('kept');
    return {
      dispatched: () => operationMocks.undoIntent.push('trash queued'),
      forget: () => operationMocks.undoIntent.push('forgotten'),
      replayWhenQueued: () =>
        operationMocks.undoIntent.push('left to the replay'),
    };
  },
}));
vi.mock('@queries/soup/cache', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/soup/cache')>()),
  dropSearchEntitiesNowAndWhenLoaded: (
    ids: Set<string>,
    matches: (item: { type: string }, id: string) => boolean
  ) => {
    operationMocks.searchDrop(ids, matches);
    return operationMocks.stopSearchDrop;
  },
  searchEntityRestorePoint: vi.fn(() => ({
    restore: operationMocks.searchRestore,
    refresh: operationMocks.searchRefresh,
  })),
}));
vi.mock('@queries/email/thread', () => ({
  fetchAndCacheThread: operationMocks.fetchAndCacheThread,
}));
vi.mock('@queries/notification/entity-mutations', () => ({
  updateNotificationsForEntities: vi.fn(async () => []),
}));
vi.mock('@queries/notification/user-notifications', () => ({
  bulkMarkNotificationsAsDone: vi.fn(async () => {}),
  bulkMarkNotificationsAsUndone: vi.fn(async () => {}),
}));
vi.mock('@service-email/client', () => ({
  emailClient: {
    getUserLabels: vi.fn(async () => ({ labels: [] })),
  },
}));

import { searchEntityRestorePoint } from '@queries/soup/cache';
import { trashEmails, undoTrashWithNotice } from './utils';

afterEach(() => {
  vi.clearAllMocks();
  operationMocks.queues = true;
  operationMocks.restoreRefused = undefined;
  operationMocks.undoIntent = [];
  operationMocks.getQueriesData.mockReturnValue([]);
  operationMocks.getQueryData.mockReturnValue(undefined);
  operationMocks.setMailboxState.mockResolvedValue(undefined);
  operationMocks.fetchAndCacheThread.mockReset();
});

describe('trashEmails', () => {
  it('trashes and restores threads across providers independently', async () => {
    const handle = trashEmails([
      { id: 'thread-a', linkId: 'link-a' },
      { id: 'thread-b', linkId: 'link-b' },
    ]);

    await handle.done;

    expect(operationMocks.setMailboxState).toHaveBeenCalledTimes(2);
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-a',
      field: 'TRASHED',
      value: true,
    });
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-b',
      field: 'TRASHED',
      value: true,
    });
    expect(operationMocks.fetchAndCacheThread).not.toHaveBeenCalled();

    await handle.undo();

    expect(operationMocks.setMailboxState).toHaveBeenCalledTimes(4);
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-a',
      field: 'TRASHED',
      value: false,
    });
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-b',
      field: 'TRASHED',
      value: false,
    });
  });

  it('undoes at once: rows come back and the restore goes out before the trash is answered', async () => {
    const list = [{ id: 'thread-a' }, { id: 'thread-b' }];
    operationMocks.getQueriesData.mockReturnValue([
      [['email', 'inbox'], { pages: [{ items: list }] }],
    ] as never);
    let answerTrash = () => {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? new Promise<void>((resolve) => {
            answerTrash = resolve;
          })
        : Promise.resolve()
    );

    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    operationMocks.setQueryData.mockClear();
    const undone = handle.undo();
    await Promise.resolve();

    expect(operationMocks.setQueryData).toHaveBeenCalledWith(
      ['email', 'inbox'],
      { pages: [{ items: list }] }
    );
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-a',
      field: 'TRASHED',
      value: false,
    });

    answerTrash();
    await handle.done;
    await undone;
  });

  it('takes the threads out of the searches before the trash is answered', () => {
    operationMocks.setMailboxState.mockReturnValue(new Promise(() => {}));
    trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);

    expect(operationMocks.searchDrop).toHaveBeenCalledTimes(1);
    const [ids, matches] = operationMocks.searchDrop.mock.calls[0];
    expect(ids).toEqual(new Set(['thread-a']));
    expect(matches({ type: 'email' }, 'thread-a')).toBe(true);
    expect(matches({ type: 'document' }, 'thread-a')).toBe(false);
    // Undo and a failed trash put back what the searches held before.
    expect(
      vi.mocked(searchEntityRestorePoint).mock.invocationCallOrder[0]
    ).toBeLessThan(operationMocks.searchDrop.mock.invocationCallOrder[0]);
    expect(operationMocks.stopSearchDrop).not.toHaveBeenCalled();
  });

  it('puts the threads back in the searches at Undo and again once the restore is answered', async () => {
    let answerRestore = () => {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? Promise.resolve()
        : new Promise<void>((resolve) => {
            answerRestore = resolve;
          })
    );
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    await handle.done;
    expect(operationMocks.searchRestore).not.toHaveBeenCalled();

    const undone = handle.undo();
    expect(operationMocks.searchRestore).toHaveBeenCalledTimes(1);
    // A search still loading no longer drops them once it lands.
    expect(
      operationMocks.stopSearchDrop.mock.invocationCallOrder[0]
    ).toBeLessThan(operationMocks.searchRestore.mock.invocationCallOrder[0]);

    // The Trash's deletion can drop them from the searches while the
    // restore is on its way.
    await vi.waitFor(() =>
      expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
        threadId: 'thread-a',
        field: 'TRASHED',
        value: false,
      })
    );
    expect(operationMocks.searchRestore).toHaveBeenCalledTimes(1);
    answerRestore();
    await undone;
    expect(operationMocks.searchRestore).toHaveBeenCalledTimes(2);
    expect(operationMocks.searchRefresh).not.toHaveBeenCalled();
  });

  it('reads the searches again when the restore fails', async () => {
    operationMocks.setMailboxState.mockImplementation(async (args) => {
      if (!args.value) throw new Error('Provider unavailable');
    });
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    await expect(handle.undo()).rejects.toThrow('Provider unavailable');
    expect(operationMocks.searchRefresh).toHaveBeenCalledTimes(1);
    await handle.done;
  });

  it('keeps an Undo on the device until its restore is sent', async () => {
    let sendRestore = () => {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? Promise.resolve()
        : new Promise<void>((resolve) => {
            sendRestore = resolve;
          })
    );
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    const undone = handle.undo();
    await vi.waitFor(() =>
      expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
        threadId: 'thread-a',
        field: 'TRASHED',
        value: false,
      })
    );
    expect(operationMocks.undoIntent).toEqual(['kept', 'trash queued']);

    sendRestore();
    await undone;
    await handle.done;
    expect(operationMocks.undoIntent).toEqual([
      'kept',
      'trash queued',
      'forgotten',
    ]);
  });

  it('rejects an undo whose restore fails, after showing the rows', async () => {
    operationMocks.setMailboxState.mockImplementation(async (args) => {
      if (!args.value) throw new Error('Provider unavailable');
    });
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    await expect(handle.undo()).rejects.toThrow('Provider unavailable');
    await handle.done;
  });

  it('tells the caller when a restore the queue admitted is refused later', async () => {
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    const onRefused = vi.fn();
    await handle.undo({ onRefused });
    operationMocks.invalidateQueries.mockClear();

    // Each batch of a large restore reports on its own; the caller hears once.
    operationMocks.restoreRefused?.();
    operationMocks.restoreRefused?.();
    expect(onRefused).toHaveBeenCalledTimes(1);
    // The legacy lists and the searches read the thread's state again.
    expect(operationMocks.invalidateQueries).toHaveBeenCalled();
    expect(operationMocks.searchRefresh).toHaveBeenCalled();
    await handle.done;
  });

  it('restores nothing when, without the queue, the trash fails while Undo waits', async () => {
    operationMocks.queues = false;
    let failTrash = (_error: Error) => {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? new Promise<void>((_resolve, reject) => {
            failTrash = reject;
          })
        : Promise.resolve()
    );
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    const undone = handle.undo();

    failTrash(new Error('Provider unavailable'));
    await expect(handle.done).rejects.toThrow('Provider unavailable');
    await undone;
    expect(operationMocks.setMailboxState).not.toHaveBeenCalledWith(
      expect.objectContaining({ value: false })
    );
  });

  it('leaves the restore to the replay once the queue the trash went into has paused', async () => {
    let answerTrash = () => {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? new Promise<void>((resolve) => {
            answerTrash = resolve;
          })
        : Promise.resolve()
    );
    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);
    // The trash is in the queue; then the cache pauses before Undo.
    operationMocks.queues = false;
    await handle.undo();
    answerTrash();
    await handle.done;

    // The paused queue can still send the trash after a restore sent now.
    expect(operationMocks.setMailboxState).not.toHaveBeenCalledWith(
      expect.objectContaining({ value: false })
    );
    expect(operationMocks.undoIntent).toEqual([
      'kept',
      'trash queued',
      'left to the replay',
    ]);
  });

  it('says once how an Undo went, whenever a refusal arrives', async () => {
    const notices = async (
      undo: (options?: { onRefused?: () => void }) => Promise<void>
    ) => {
      const said: string[] = [];
      const handle = { done: Promise.resolve(), undo };
      await undoTrashWithNotice(handle, {
        restored: () => said.push('restored'),
        failed: () => said.push('failed'),
      });
      return said;
    };

    // One batch of several is refused before the others are admitted.
    expect(
      await notices(async (options) => {
        options?.onRefused?.();
      })
    ).toEqual(['failed']);
    expect(
      await notices(async (options) => {
        options?.onRefused?.();
        throw new Error('refused');
      })
    ).toEqual(['failed']);
    expect(await notices(async () => {})).toEqual(['restored']);

    // Admitted, then refused once the queue reaches it.
    let refuse = () => {};
    const said = await notices(async (options) => {
      refuse = () => options?.onRefused?.();
    });
    refuse();
    expect(said).toEqual(['restored', 'failed']);
  });

  it('reverts nothing more when a trash Undo already restored fails in part', async () => {
    const answers: Record<string, (error?: Error) => void> = {};
    operationMocks.setMailboxState.mockImplementation((args) =>
      args.value
        ? new Promise<void>((resolve, reject) => {
            answers[args.threadId] = (error) =>
              error ? reject(error) : resolve();
          })
        : Promise.resolve()
    );
    const handle = trashEmails([
      { id: 'thread-a', linkId: 'link-a' },
      { id: 'thread-b', linkId: 'link-b' },
    ]);
    await handle.undo();

    answers['thread-a']?.();
    answers['thread-b']?.(new Error('Provider unavailable'));
    await expect(handle.done).rejects.toThrow('Provider unavailable');
    expect(
      operationMocks.setMailboxState.mock.calls.filter(([args]) => !args.value)
    ).toHaveLength(2);
  });

  it('lets the server resolve the owning inbox when linkId is missing', async () => {
    const handle = trashEmails([{ id: 'thread-b' }]);
    await handle.done;
    expect(operationMocks.fetchAndCacheThread).not.toHaveBeenCalled();
    expect(operationMocks.fetchQuery).not.toHaveBeenCalled();
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-b',
      field: 'TRASHED',
      value: true,
    });
  });

  it('works for Outlook without Gmail system labels', async () => {
    operationMocks.fetchQuery.mockResolvedValue({ labels: [] });
    const handle = trashEmails([{ id: 'outlook-thread', linkId: 'outlook' }]);
    await handle.done;
    expect(operationMocks.fetchQuery).not.toHaveBeenCalled();
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'outlook-thread',
      field: 'TRASHED',
      value: true,
    });
  });

  it('surfaces an API failure and rejects done', async () => {
    operationMocks.setMailboxState.mockRejectedValue(
      new Error('Provider unavailable')
    );

    const handle = trashEmails([{ id: 'thread-a', linkId: 'link-a' }]);

    await expect(handle.done).rejects.toThrow();
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-a',
      field: 'TRASHED',
      value: true,
    });
  });

  it('reverts threads that trashed when a sibling fails', async () => {
    operationMocks.setMailboxState.mockImplementation(async (args) => {
      if (args.threadId === 'thread-b' && args.value)
        throw new Error('Provider unavailable');
    });

    const handle = trashEmails([
      { id: 'thread-a', linkId: 'link-a' },
      { id: 'thread-b', linkId: 'link-b' },
    ]);

    await expect(handle.done).rejects.toThrow();

    // thread-a trashed, thread-b failed -> thread-a is reverted so the server
    // matches the rolled-back UI, and undo has nothing left to restore.
    expect(operationMocks.setMailboxState).toHaveBeenCalledWith({
      threadId: 'thread-a',
      field: 'TRASHED',
      value: false,
    });
    // Its deletion may have dropped it from the searches.
    expect(operationMocks.searchRestore).toHaveBeenCalledTimes(1);
    expect(operationMocks.stopSearchDrop).toHaveBeenCalled();

    await handle.undo();
    expect(operationMocks.setMailboxState).not.toHaveBeenCalledWith(
      expect.objectContaining({ value: false, threadId: 'thread-b' })
    );
  });
});
