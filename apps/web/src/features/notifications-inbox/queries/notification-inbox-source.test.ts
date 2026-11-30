import { fireAndForget } from '@core/util/fireAndForget';
import { createFakeAttentionFeedClient } from '@queries/attention-feed/tests/fake-client';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  InboxFeedSource,
  InboxScope,
} from '../context/notifications-inbox-context';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import {
  inboxEntry,
  inboxPage,
  removedPatch,
  upsertedPatch,
} from '../tests/wire';
import {
  createNotificationInboxSource,
  type NotificationInboxSourceOptions,
} from './notification-inbox-source';

// Row mapping imports allBlocks, which loads every block module; one of them
// opens a websocket that jsdom rejects after the test ends.
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: () => 'Untitled',
  itemToSafeName: (item: { name?: string }) => item.name ?? 'Untitled',
}));

/** The id every clear started in these tests gets. */
const CLEAR_ID = '0193b1ea-a542-7589-893b-2b4a509c1e76';
vi.mock('uuid', () => ({ v7: () => '0193b1ea-a542-7589-893b-2b4a509c1e76' }));

const disposals: Array<() => void> = [];
afterEach(() => {
  for (const dispose of disposals.splice(0)) dispose();
  vi.useRealTimers();
});

/** Let timers at zero and the cache's promise chains run out. */
const flush = async () => {
  for (let i = 0; i < 5; i++) await vi.advanceTimersByTimeAsync(0);
};

const WIRE_SCOPE = { rowTypes: [] };

const docA = inboxEntry({
  docId: 'doc-a',
  sortAt: '2026-02-01T10:09:00Z',
  rows: [
    {
      id: 'document:doc-a#top_level',
      latestAt: '2026-02-01T10:09:00Z',
    },
    {
      id: 'document:doc-a#task',
      rowType: 'TASK',
      latestAt: '2026-02-01T10:08:00Z',
    },
  ],
});
const docB = inboxEntry({
  docId: 'doc-b',
  sortAt: '2026-02-01T10:05:00Z',
  rows: [
    {
      id: 'document:doc-b#top_level',
      latestAt: '2026-02-01T10:05:00Z',
    },
  ],
});
const docC = inboxEntry({
  docId: 'doc-c',
  sortAt: '2026-02-01T10:07:00Z',
  rows: [
    {
      id: 'document:doc-c#top_level',
      latestAt: '2026-02-01T10:07:00Z',
    },
  ],
});

function setup(
  mutationData: Record<string, unknown> = {},
  scope: () => InboxScope = () => ({
    rowTypes: ALL_INBOX_ROW_TYPES,
    allKinds: true,
  }),
  includeRow?: NotificationInboxSourceOptions['includeRow']
) {
  const fake = createFakeAttentionFeedClient(mutationData);
  const revalidateNotifications = vi.fn(async () => {});
  const restoreNotifications = vi.fn();
  const overrideNotificationsDone = vi.fn(() => restoreNotifications);
  let feed!: InboxFeedSource;
  // The gateway's hint that a clear changed, as another device causes.
  let hintClear: (clearId: string) => void = () => {};
  const dispose = createRoot((rootDispose) => {
    feed = createNotificationInboxSource({
      client: () => fake.client,
      cacheHost: () => fake.host,
      scope,
      enabled: () => true,
      includeRow,
      onClearUpdated: (listener) => {
        hintClear = listener;
      },
      overrideNotificationsDone,
      revalidateNotifications,
    });
    return rootDispose;
  });
  disposals.push(dispose);
  const rowIds = () => feed.rows()?.map((row) => row.id);
  const row = (id: string) => {
    const found = feed.rows()?.find((candidate) => candidate.id === id);
    if (!found) throw new Error(`${id} missing`);
    return found;
  };
  return {
    fake,
    feed,
    rowIds,
    row,
    hintClear: (clearId: string) => hintClear(clearId),
    overrideNotificationsDone,
    restoreNotifications,
    revalidateNotifications,
  };
}

async function loaded(mutationData: Record<string, unknown> = {}) {
  const context = setup(mutationData);
  await flush();
  context.fake.queries[0].resolve(inboxPage([docA, docB]));
  await flush();
  return context;
}

/** Every row id the feed lists, as each change lists them. */
function watchRowIds(feed: InboxFeedSource) {
  const listed: string[][] = [];
  createRoot((dispose) => {
    disposals.push(dispose);
    createComputed(() => {
      const ids = feed.rows()?.map((row) => row.id);
      if (ids) listed.push(ids);
    });
  });
  return { ever: () => new Set(listed.flat()) };
}

/** A clear as the server reports it, of task rows unless told, started at 10:30. */
const wireClear = (
  status: string,
  fields: {
    rowCount?: number;
    revision?: number;
    clearId?: string;
    rowTypes?: string[];
  } = {}
) => ({
  clearId: fields.clearId ?? CLEAR_ID,
  status,
  rowTypes: fields.rowTypes ?? ['TASK'],
  unreadOnly: false,
  since: null,
  asOf: '2026-02-01T10:30:00+00:00',
  rowCount: fields.rowCount ?? 6,
  revision: fields.revision ?? 1,
});

/** Answers for the reads of clears, in order; the last one repeats. */
const clearReads = (...answers: unknown[][]) => {
  let read = 0;
  return () => ({
    user: {
      notificationInboxClears: answers[Math.min(read++, answers.length - 1)],
    },
  });
};

const doneResult = {
  MarkNotificationInboxRowsDone: {
    markNotificationInboxRowsDone: { rowIds: [], undoToken: 'undo-1' },
  },
};

describe('createNotificationInboxSource', () => {
  it('reads the inbox and lists every row newest first', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = setup();
    await flush();
    expect(feed.rows()).toBeUndefined();
    expect(fake.queries[0].variables).toEqual({
      input: { scope: WIRE_SCOPE, limit: 50, cursor: null },
    });
    expect(fake.subscriptions[0].variables).toEqual({ scope: WIRE_SCOPE });

    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();

    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-a#task',
      'document:doc-b#top_level',
    ]);
  });

  it('changes the server scope when all known categories become explicitly selected', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake } = setup({}, scope);
    await flush();
    expect(fake.queries[0].variables).toEqual({
      input: { scope: WIRE_SCOPE, limit: 50, cursor: null },
    });

    setScope({ rowTypes: ALL_INBOX_ROW_TYPES });
    await flush();
    const selectedScope = {
      rowTypes: expect.arrayContaining([
        'EMAIL',
        'TASK',
        'PASSWORD_ACCESS_REQUESTED',
      ]),
    };
    expect(fake.queries.at(-1)?.variables).toEqual({
      input: { scope: selectedScope, limit: 50, cursor: null },
    });
    expect(fake.subscriptions.at(-1)?.variables).toEqual({
      scope: selectedScope,
    });
  });

  it('writes live changes into the cached pages without a read', async () => {
    vi.useFakeTimers();
    const { fake, rowIds } = await loaded();
    const reads = fake.queries.length;

    fake.subscriptions[0].next({
      notificationInboxUpdates: [
        upsertedPatch(docC),
        removedPatch('document:doc-a'),
      ],
    });
    await flush();

    expect(fake.queries).toHaveLength(reads);
    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('keeps the object of a row a live change did not touch', async () => {
    vi.useFakeTimers();
    const { fake, row } = await loaded();
    const untouched = row('document:doc-a#top_level');

    fake.subscriptions[0].next({
      notificationInboxUpdates: [
        upsertedPatch(
          inboxEntry({
            docId: 'doc-b',
            sortAt: '2026-03-01T00:00:00Z',
            rows: [
              {
                id: 'document:doc-b#top_level',
                latestAt: '2026-03-01T00:00:00Z',
                revision: 'rev-b-2',
                notificationIds: ['n-b-1', 'n-b-2'],
              },
            ],
          })
        ),
      ],
    });
    await flush();

    expect(row('document:doc-b#top_level').count).toBe(2);
    expect(row('document:doc-a#top_level')).toBe(untouched);
  });

  it('marks one row done at its revision and hides only that row', async () => {
    vi.useFakeTimers();
    const { fake, feed, row, rowIds, overrideNotificationsDone } =
      await loaded(doneResult);

    await feed.markDone([row('document:doc-a#task')]);

    expect(fake.mutations[0]).toEqual({
      name: 'MarkNotificationInboxRowsDone',
      variables: {
        input: {
          rows: [
            { id: 'document:doc-a#task', revision: 'rev-document:doc-a#task' },
          ],
        },
      },
    });
    expect(overrideNotificationsDone).toHaveBeenCalledWith([
      'n-document:doc-a#task',
    ]);
    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('shows the row again when the done fails', async () => {
    vi.useFakeTimers();
    const { feed, row, rowIds, restoreNotifications } = await loaded();

    await expect(feed.markDone([row('document:doc-a#task')])).rejects.toThrow();

    expect(restoreNotifications).toHaveBeenCalled();
    expect(rowIds()).toContain('document:doc-a#task');
  });

  const stacked = inboxEntry({
    docId: 'doc-s',
    sortAt: '2026-02-01T10:09:00Z',
    rows: [
      {
        id: 'document:doc-s#top_level',
        latestAt: '2026-02-01T10:09:00Z',
        notificationIds: ['n-3', 'n-2', 'n-1'],
      },
    ],
  });

  async function loadedStack(mutationData: Record<string, unknown> = {}) {
    const context = setup(mutationData);
    await flush();
    context.fake.queries[0].resolve(inboxPage([stacked]));
    await flush();
    return context;
  }

  it('hides one notification of a stack and completes only it', async () => {
    vi.useFakeTimers();
    const { fake, feed, row, overrideNotificationsDone } = await loadedStack({
      MarkNotificationInboxNotificationDone: {
        markNotificationInboxNotificationDone: {
          patches: [],
          undoToken: 'undo-n-2',
        },
      },
    });
    const stack = row('document:doc-s#top_level');

    await feed.markNotificationDone(stack, stack.content.notifications[1]);

    expect(fake.mutations[0]).toEqual({
      name: 'MarkNotificationInboxNotificationDone',
      variables: {
        input: {
          rowId: 'document:doc-s#top_level',
          notificationId: 'n-2',
          scope: WIRE_SCOPE,
        },
      },
    });
    expect(overrideNotificationsDone).toHaveBeenCalledWith(['n-2']);
    const after = row('document:doc-s#top_level');
    expect(after.count).toBe(2);
    expect(after.content.notifications.map(({ id }) => id)).toEqual([
      'n-3',
      'n-1',
    ]);
  });

  it('shows the notification again when its done fails', async () => {
    vi.useFakeTimers();
    const { feed, row, restoreNotifications } = await loadedStack();
    const stack = row('document:doc-s#top_level');

    await expect(
      feed.markNotificationDone(stack, stack.content.notifications[1])
    ).rejects.toThrow();

    expect(restoreNotifications).toHaveBeenCalled();
    expect(row('document:doc-s#top_level').count).toBe(3);
  });

  it('clears the inbox in one call under its own id, hiding the rows it takes, and undoes it by that id', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      UndoNotificationInboxClear: {
        undoNotificationInboxClear: { clear: wireClear('UNDONE') },
      },
    });

    const cleared = await feed.clear({
      rowTypes: ['task'],
      unreadOnly: false,
    });

    expect(cleared).toMatchObject({ count: 6, complete: true });
    expect(cleared.finished).toBeUndefined();
    const clears = fake.mutations.filter(
      ({ name }) => name === 'ClearNotificationInbox'
    );
    expect(clears.map(({ variables }) => variables)).toEqual([
      {
        input: {
          clearId: CLEAR_ID,
          scope: { rowTypes: ['TASK'] },
          since: null,
        },
      },
    ]);
    // Only the task row matches what was cleared.
    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-b#top_level',
    ]);

    await cleared.undo();
    const undos = fake.mutations.filter(
      ({ name }) => name === 'UndoNotificationInboxClear'
    );
    const sent = clears[0].variables.input as { clearId: string };
    expect(undos.map(({ variables }) => variables)).toEqual([
      { input: { clearId: sent.clearId } },
    ]);
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('keeps the rows an undo restored when an older copy of the clear is read late', async () => {
    vi.useFakeTimers();
    const { feed, hintClear, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      UndoNotificationInboxClear: {
        undoNotificationInboxClear: {
          clear: wireClear('UNDONE', { revision: 2 }),
        },
      },
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        // A hint sent when the clear finished, read after the undo.
        [wireClear('DONE')]
      ),
    });

    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    await cleared.undo();
    expect(rowIds()).toContain('document:doc-a#task');

    hintClear(CLEAR_ID);
    await flush();
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('hides a row listed under a cleared kind besides its own', async () => {
    vi.useFakeTimers();
    const mentioned = inboxEntry({
      docId: 'doc-m',
      sortAt: '2026-02-01T10:10:00Z',
      rows: [
        {
          id: 'document:doc-m#top_level',
          rowType: 'DISCUSSION_MENTION',
          alsoListedAs: ['DISCUSSION_MESSAGES'],
          latestAt: '2026-02-01T10:10:00Z',
        },
      ],
    });
    const { fake, feed, rowIds } = setup({
      ClearNotificationInbox: {
        clearNotificationInbox: {
          clear: wireClear('DONE', { rowTypes: ['DISCUSSION_MESSAGES'] }),
        },
      },
    });
    await flush();
    fake.queries[0].resolve(inboxPage([mentioned, docA]));
    await flush();

    await feed.clear({ rowTypes: ['discussion_messages'], unreadOnly: false });

    // Comments that mention you are comments too.
    expect(rowIds()).toEqual(['document:doc-a#task']);
  });

  it('keeps hiding what a clear still at work takes, and announces its end', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: {
          clear: wireClear('APPLYING', { rowCount: 2 }),
        },
      },
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        [wireClear('APPLYING', { rowCount: 40, revision: 2 })],
        [wireClear('DONE', { rowCount: 90, revision: 3 })]
      ),
    });

    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    expect(cleared).toMatchObject({ count: 2, complete: false });
    let finished: number | undefined;
    fireAndForget(
      (async () => {
        finished = await cleared.finished;
      })(),
      'test'
    );

    // The inbox is read again; the server hasn't reached the task row yet.
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    // A task row the server hasn't reached yet arrives with a later page:
    // it is hidden too. One from after the clear started is not.
    const later = inboxEntry({
      docId: 'doc-d',
      sortAt: '2026-02-01T10:40:00Z',
      rows: [
        {
          id: 'document:doc-d#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:20:00Z',
        },
      ],
    });
    const arrived = inboxEntry({
      docId: 'doc-e',
      sortAt: '2026-02-01T10:45:00Z',
      rows: [
        {
          id: 'document:doc-e#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:45:00Z',
        },
      ],
    });
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(later), upsertedPatch(arrived)],
    });
    await flush();
    expect(rowIds()).not.toContain('document:doc-d#task');
    expect(rowIds()).toContain('document:doc-e#task');

    // Still at work on the first poll, done on the second.
    await vi.advanceTimersByTimeAsync(2_000);
    expect(finished).toBeUndefined();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(finished).toBe(90);
  });

  it('keeps hiding what a clear takes from a page read while it runs, until the inbox is read after it', async () => {
    vi.useFakeTimers();
    let reply: (data: unknown) => void = () => {};
    const { fake, feed, rowIds } = setup({
      ClearNotificationInbox: () =>
        new Promise((resolve) => {
          reply = resolve;
        }),
    });
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB], 'cursor-2'));
    await flush();
    const older = inboxEntry({
      docId: 'doc-old',
      sortAt: '2026-02-01T10:01:00Z',
      rows: [
        { id: 'document:doc-old#top_level', latestAt: '2026-02-01T10:01:00Z' },
      ],
    });

    const clearing = feed.clear({
      rowTypes: ['discussion_messages', 'task'],
      unreadOnly: false,
    });
    const watched = watchRowIds(feed);
    await flush();
    expect(rowIds()).toEqual([]);

    // Every loaded row is hidden, so the view reads the next page, which the
    // server has not reached yet.
    fireAndForget(feed.loadMore(), 'test');
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([older]));
    await flush();
    expect(rowIds()).toEqual([]);

    // A notification that arrives before the reply says when the clear
    // started waits for it.
    const arrived = inboxEntry({
      docId: 'doc-new',
      sortAt: '2030-01-01T00:00:00Z',
      rows: [
        { id: 'document:doc-new#top_level', latestAt: '2030-01-01T00:00:00Z' },
      ],
    });
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(arrived)],
    });
    await flush();
    expect(rowIds()).toEqual([]);

    const reads = fake.queries.length;
    reply({
      clearNotificationInbox: {
        clear: wireClear('DONE', { rowTypes: ['DISCUSSION_MESSAGES', 'TASK'] }),
      },
    });
    const cleared = await clearing;
    await flush();
    expect(cleared).toMatchObject({ complete: true });
    // It arrived after the clear started, so it is not cleared. The inbox is
    // read again; until that read lands the rows stay hidden.
    expect(fake.queries.length).toBeGreaterThan(reads);
    expect(rowIds()).toEqual(['document:doc-new#top_level']);
    fake.queries.at(-1)?.resolve(inboxPage([arrived]));
    await flush();

    expect(rowIds()).toEqual(['document:doc-new#top_level']);
    expect([...watched.ever()]).toEqual(['document:doc-new#top_level']);
  });

  it('keeps hiding what a clear at work took until the inbox is read after it ends', async () => {
    vi.useFakeTimers();
    const everything = ['DISCUSSION_MESSAGES', 'TASK'];
    const { fake, feed, hintClear, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: {
          clear: wireClear('APPLYING', { rowTypes: everything }),
        },
      },
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        [wireClear('DONE', { rowTypes: everything, revision: 3 })]
      ),
    });
    const clearing = feed.clear({
      rowTypes: ['discussion_messages', 'task'],
      unreadOnly: false,
    });
    const watched = watchRowIds(feed);
    const cleared = await clearing;
    let finished: number | undefined;
    fireAndForget(
      (async () => {
        finished = await cleared.finished;
      })(),
      'test'
    );
    // The inbox read after the reply: the server has not reached doc-c yet.
    fake.queries.at(-1)?.resolve(inboxPage([docC]));
    await flush();
    expect(rowIds()).toEqual([]);

    // The clear ends; its end is announced, and the inbox read again.
    const reads = fake.queries.length;
    hintClear(CLEAR_ID);
    await flush();
    expect(finished).toBe(6);
    expect(fake.queries.length).toBeGreaterThan(reads);
    expect(rowIds()).toEqual([]);

    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();
    expect(rowIds()).toEqual([]);
    expect(watched.ever().size).toBe(0);
  });

  it('keeps hiding a finished clear whose start reply comes after its end', async () => {
    vi.useFakeTimers();
    let reply: (data: unknown) => void = () => {};
    const { fake, feed, hintClear, rowIds } = setup({
      ClearNotificationInbox: () =>
        new Promise((resolve) => {
          reply = resolve;
        }),
      NotificationInboxClears: (() => {
        const answer = clearReads(
          // Nothing at work when the inbox opens.
          [],
          [wireClear('DONE', { revision: 3 })]
        );
        let read = 0;
        // Later reads are slow to answer.
        return () => (read++ < 2 ? answer() : new Promise<never>(() => {}));
      })(),
    });
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB], 'cursor-2'));
    await flush();
    const clearing = feed.clear({ rowTypes: ['task'], unreadOnly: false });
    const watched = watchRowIds(feed);
    await flush();

    const later = inboxEntry({
      docId: 'doc-later',
      sortAt: '2026-02-01T10:06:00Z',
      rows: [
        {
          id: 'document:doc-later#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:06:00Z',
        },
      ],
    });
    // The hint that it ended is read before the reply from its start, and
    // the inbox is read again.
    hintClear(CLEAR_ID);
    await flush();
    const reread = fake.queries.at(-1);
    expect(reread).not.toBe(fake.queries[0]);
    reply({ clearNotificationInbox: { clear: wireClear('APPLYING') } });
    await clearing;
    await flush();
    // That read lags the clear, and another read follows it.
    reread?.resolve(inboxPage([docA, docB, later]));
    await flush();
    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-b#top_level',
    ]);

    expect(watched.ever()).not.toContain('document:doc-later#task');
    expect(watched.ever()).not.toContain('document:doc-a#task');
  });

  it('keeps hiding a cleared row the read after the clear still lists, until the clear is undone elsewhere', async () => {
    vi.useFakeTimers();
    const { fake, feed, hintClear, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        [wireClear('UNDONE', { revision: 4 })]
      ),
    });
    const later = inboxEntry({
      docId: 'doc-later',
      sortAt: '2026-02-01T10:02:00Z',
      rows: [
        {
          id: 'document:doc-later#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:02:00Z',
        },
      ],
    });
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    const watched = watchRowIds(feed);
    // The replica the read comes from has not seen the clear yet.
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB, later]));
    await flush();
    expect(watched.ever()).not.toContain('document:doc-later#task');
    expect(watched.ever()).not.toContain('document:doc-a#task');

    // Another device undoes it.
    hintClear(CLEAR_ID);
    await flush();
    expect(rowIds()).toContain('document:doc-a#task');
    expect(rowIds()).toContain('document:doc-later#task');
  });

  it('hides what a finished clear took again when its undo fails', async () => {
    vi.useFakeTimers();
    let reply: (data: unknown) => void = () => {};
    const { fake, feed, rowIds } = setup({
      ClearNotificationInbox: () =>
        new Promise((resolve) => {
          reply = resolve;
        }),
      UndoNotificationInboxClear: () => Promise.reject(new Error('offline')),
    });
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB], 'cursor-2'));
    await flush();
    const later = inboxEntry({
      docId: 'doc-later',
      sortAt: '2026-02-01T10:02:00Z',
      rows: [
        {
          id: 'document:doc-later#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:02:00Z',
        },
      ],
    });
    const clearing = feed.clear({ rowTypes: ['task'], unreadOnly: false });
    await flush();
    // A page read while the clear runs.
    fireAndForget(feed.loadMore(), 'test');
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([later]));
    await flush();
    reply({ clearNotificationInbox: { clear: wireClear('DONE') } });
    const cleared = await clearing;
    await flush();

    // Undone before the read after the clear lands, but the undo fails.
    await expect(cleared.undo()).rejects.toThrow();
    await flush();

    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('shows a row the read after a clear still lists once the next read lists it too', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      NotificationInboxClears: clearReads([]),
    });
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    // Read once more: the server kept it.
    await vi.advanceTimersByTimeAsync(2_000);
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('keeps hiding a row the read after a clear still lists while the next read fails, until one lands', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      NotificationInboxClears: clearReads([]),
    });
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    // The next read fails: it says nothing of whether the server kept it.
    await vi.advanceTimersByTimeAsync(2_000);
    fake.queries.at(-1)?.fail('unavailable');
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    // The one after lands, still listing it: the server kept it.
    await vi.advanceTimersByTimeAsync(4_000);
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('shows a row the read after a clear still lists once every recheck has failed', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      NotificationInboxClears: clearReads([]),
    });
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    for (const wait of [2_000, 4_000, 8_000, 16_000]) {
      await vi.advanceTimersByTimeAsync(wait);
      expect(rowIds()).not.toContain('document:doc-a#task');
      fake.queries.at(-1)?.fail('unavailable');
      await flush();
    }
    // Hiding stays bounded: it shows as the last read that landed listed it.
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('keeps hiding a row the read after a clear still lists when a change of filter cuts the next read short', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake, feed, rowIds } = setup(
      {
        ClearNotificationInbox: {
          clearNotificationInbox: { clear: wireClear('DONE') },
        },
        NotificationInboxClears: clearReads([]),
      },
      scope
    );
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    // The next read starts, then the filter changes before it lands.
    await vi.advanceTimersByTimeAsync(2_000);
    setScope({ rowTypes: ALL_INBOX_ROW_TYPES });
    await flush();

    expect(rowIds()).not.toContain('document:doc-a#task');
  });

  it('shows what an undo restored when its reply and hint are lost and the first read of the clear fails', async () => {
    vi.useFakeTimers();
    let reads = 0;
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      UndoNotificationInboxClear: () => Promise.reject(new Error('offline')),
      NotificationInboxClears: () => {
        reads += 1;
        // Nothing at work when the inbox opens; then the read fails.
        if (reads === 1) return { user: { notificationInboxClears: [] } };
        if (reads === 2) return Promise.reject(new Error('offline'));
        return {
          user: {
            notificationInboxClears: [wireClear('UNDONE', { revision: 4 })],
          },
        };
      },
    });
    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    // The server finished the undo, but its reply and hint are lost.
    await expect(cleared.undo()).rejects.toThrow();
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    await vi.advanceTimersByTimeAsync(2_000);
    await flush();
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('shows what an undo restored when its reply is lost after the server finished it', async () => {
    vi.useFakeTimers();
    let failUndo: (error: Error) => void = () => {};
    const { fake, feed, hintClear, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      UndoNotificationInboxClear: () =>
        new Promise((_, reject) => {
          failUndo = reject;
        }),
      NotificationInboxClears: clearReads(
        [],
        [wireClear('UNDONE', { revision: 4 })]
      ),
    });
    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    // The replica the read comes from has not seen the clear yet.
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    const undoFailed = expect(cleared.undo()).rejects.toThrow();
    await flush();
    // The server finishes the undo and says so, but its reply is lost.
    hintClear(CLEAR_ID);
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    failUndo(new Error('offline'));
    await undoFailed;
    await flush();

    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('hides only the revision a clear took again when its undo fails', async () => {
    vi.useFakeTimers();
    let failUndo: (error: Error) => void = () => {};
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      UndoNotificationInboxClear: () =>
        new Promise((_, reject) => {
          failUndo = reject;
        }),
      NotificationInboxClears: clearReads([], [wireClear('DONE')]),
    });
    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    const undoFailed = expect(cleared.undo()).rejects.toThrow();
    await flush();
    // A newer notification reaches the row while the undo is out.
    const newer = inboxEntry({
      docId: 'doc-a',
      sortAt: '2026-02-01T10:40:00Z',
      rows: [
        {
          id: 'document:doc-a#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:40:00Z',
          revision: 'rev-newer',
        },
      ],
    });
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(newer)],
    });
    await flush();
    failUndo(new Error('offline'));
    await undoFailed;
    await flush();

    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('keeps a newer done of a row when another device undoes the clear that hid it', async () => {
    vi.useFakeTimers();
    const { fake, feed, hintClear, row, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
      MarkNotificationInboxRowsDone: () => new Promise(() => {}),
      NotificationInboxClears: clearReads(
        [],
        [wireClear('UNDONE', { revision: 4 })]
      ),
    });
    await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    const newer = inboxEntry({
      docId: 'doc-a',
      sortAt: '2026-02-01T10:40:00Z',
      rows: [
        {
          id: 'document:doc-a#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:40:00Z',
          revision: 'rev-newer',
        },
      ],
    });
    fake.queries.at(-1)?.resolve(inboxPage([newer, docB]));
    await flush();
    fireAndForget(feed.markDone([row('document:doc-a#task')]), 'test');
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    hintClear(CLEAR_ID);
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');
  });

  it('drops a row read here under Unread once a clear takes it', async () => {
    vi.useFakeTimers();
    const { fake, feed, hintClear, row, rowIds } = setup(
      {
        MarkNotificationInboxRowsSeen: {
          markNotificationInboxRowsSeen: {
            patches: [removedPatch(docB.groupId)],
          },
        },
        NotificationInboxClears: clearReads(
          [],
          [wireClear('DONE', { rowTypes: ['DISCUSSION_MESSAGES'] })]
        ),
      },
      () => ({
        rowTypes: ALL_INBOX_ROW_TYPES,
        allKinds: true,
        unreadOnly: true,
      })
    );
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();
    await feed.markSeen([row('document:doc-b#top_level')]);
    await flush();
    expect(rowIds()).toContain('document:doc-b#top_level');

    // Another device clears comments.
    hintClear(CLEAR_ID);
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();
    fireAndForget(feed.refresh(), 'test');
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();

    expect(rowIds()).not.toContain('document:doc-b#top_level');
  });

  it('keeps cleared rows hidden when a live change still being written lands after the read that follows the clear', async () => {
    vi.useFakeTimers();
    const { fake, feed } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: {
          clear: wireClear('DONE', {
            rowTypes: ['DISCUSSION_MESSAGES', 'TASK'],
          }),
        },
      },
      NotificationInboxClears: clearReads([]),
    });
    // The cache is slow to answer, as with a large page.
    let answerRead: () => void = () => {};
    const readQuery = fake.host.readQuery.bind(fake.host);
    fake.host.readQuery = async (args) => {
      const read = await readQuery(args);
      await new Promise<void>((resolve) => {
        answerRead = resolve;
      });
      return read;
    };

    const clearing = feed.clear({
      rowTypes: ['discussion_messages', 'task'],
      unreadOnly: false,
    });
    const watched = watchRowIds(feed);
    // The server removes doc-a as it clears; writing that starts now.
    fake.subscriptions[0].next({
      notificationInboxUpdates: [removedPatch('document:doc-a')],
    });
    await clearing;
    await flush();
    // The read after the clear lands first: nothing is left.
    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();
    answerRead();
    await flush();
    answerRead();
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();

    expect(watched.ever().size).toBe(0);
  });

  it('places a live change in the page a read brought, not in the one it replaced, while the read is being stored', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();

    const refreshing = feed.refresh();
    await flush();
    // doc-a has left the inbox. The cache shows the read before storing it.
    const read = fake.queries.at(-1)?.resolveUnstored(inboxPage([docB]));
    await refreshing;
    await flush();
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    read?.store();
    await flush();

    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('removes a group from a page that loaded while the removal was being written', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = setup();
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB], 'cursor-2'));
    await flush();
    const older = inboxEntry({
      docId: 'doc-old',
      sortAt: '2026-02-01T10:01:00Z',
      rows: [
        { id: 'document:doc-old#top_level', latestAt: '2026-02-01T10:01:00Z' },
      ],
    });
    // The cache is slow to answer the removal's read of the loaded pages.
    let answerRead: () => void = () => {};
    const readQuery = fake.host.readQuery.bind(fake.host);
    fake.host.readQuery = async (args) => {
      const read = await readQuery(args);
      await new Promise<void>((resolve) => {
        answerRead = resolve;
      });
      return read;
    };

    fake.subscriptions[0].next({
      notificationInboxUpdates: [removedPatch('document:doc-old')],
    });
    await flush();
    // The next page loads meanwhile, read before the server removed doc-old.
    fireAndForget(feed.loadMore(), 'test');
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([older]));
    await flush();
    fake.host.readQuery = readQuery;
    answerRead();
    await flush();

    expect(rowIds()).not.toContain('document:doc-old#top_level');
  });

  it('drops a live change still waiting on a read being stored when the filter changes', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ['task'],
    });
    const { fake, feed, rowIds } = setup({}, scope);
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();

    const refreshing = feed.refresh();
    await flush();
    const read = fake.queries.at(-1)?.resolveUnstored(inboxPage([docA, docB]));
    await refreshing;
    await flush();
    // Under the old filter, doc-a leaves; that waits on the read's write.
    fake.subscriptions[0].next({
      notificationInboxUpdates: [removedPatch('document:doc-a')],
    });
    await flush();
    setScope({ rowTypes: ALL_INBOX_ROW_TYPES, allKinds: true });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    read?.store();
    await flush();

    expect(rowIds()).toContain('document:doc-a#top_level');
  });

  it('waits for a page the feed read by itself to be stored before placing a change in it', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake, rowIds } = setup({}, scope);
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();
    setScope({ rowTypes: ['task'] });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([]));
    await flush();

    // Back to every kind: the feed reads that page again by itself.
    setScope({ rowTypes: ALL_INBOX_ROW_TYPES, allKinds: true });
    await flush();
    fake.subscriptions.at(-1)?.next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    // doc-a has left the inbox. The cache shows the read before storing it.
    const read = fake.queries.at(-1)?.resolveUnstored(inboxPage([docB]));
    await flush();
    read?.store();
    await flush();

    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('reads the inbox again instead of placing a live change when the read before it is not stored in time', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();

    const refreshing = feed.refresh();
    await flush();
    // doc-a has left the inbox. The cache is slow to store the read.
    const read = fake.queries.at(-1)?.resolveUnstored(inboxPage([docB]));
    await refreshing;
    await flush();
    const reads = fake.queries.length;
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    await vi.advanceTimersByTimeAsync(10_000);

    expect(fake.queries.length).toBe(reads + 1);
    expect(rowIds()).toEqual(['document:doc-b#top_level']);
    read?.store();
    // The read comes from a replica that has not seen doc-c yet.
    fake.queries.at(-1)?.resolve(inboxPage([docB]));
    await flush();
    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('reads the inbox again instead of placing a live change when the read before it could not be stored', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();

    const refreshing = feed.refresh();
    await flush();
    // doc-a has left the inbox. Storing the read fails.
    const read = fake.queries.at(-1)?.resolveUnstored(inboxPage([docB]));
    await refreshing;
    await flush();
    const reads = fake.queries.length;
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    read?.lose();
    await flush();

    expect(fake.queries.length).toBe(reads + 1);
    expect(rowIds()).not.toContain('document:doc-a#top_level');
    // The read comes from a replica that has not seen doc-c yet.
    fake.queries.at(-1)?.resolve(inboxPage([docB]));
    await flush();
    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('reads the inbox again instead of placing a live change when the read before it came back in part', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();

    const refreshing = feed.refresh();
    await flush();
    // doc-a has left the inbox; some fields of the read failed.
    fake.queries.at(-1)?.resolvePartial(inboxPage([docB]), 'partly');
    await refreshing;
    await flush();
    const reads = fake.queries.length;
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();

    expect(fake.queries.length).toBe(reads + 1);
    expect(rowIds()).not.toContain('document:doc-a#top_level');
  });

  it('places live changes again once the inbox is read after a filter whose read could not be stored', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake, rowIds } = setup({}, scope);
    await flush();
    fake.queries[0].resolveUnstored(inboxPage([docA, docB])).lose();
    await flush();
    setScope({ rowTypes: ALL_INBOX_ROW_TYPES });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();

    // The page the old filter could not store is gone; one read settles it.
    fake.subscriptions.at(-1)?.next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    const reads = fake.queries.length;
    fake.subscriptions.at(-1)?.next({
      notificationInboxUpdates: [removedPatch('document:doc-a')],
    });
    await flush();

    expect(fake.queries.length).toBe(reads);
    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });

  it('reads the inbox even while a live change is stuck being written', async () => {
    vi.useFakeTimers();
    const { fake, feed } = await loaded();
    // The cache takes the change's write and never answers.
    fake.host.writeQuery = () => new Promise(() => {});
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    const reads = fake.queries.length;

    fireAndForget(feed.refresh(), 'test');
    await vi.advanceTimersByTimeAsync(10_000);

    expect(fake.queries.length).toBe(reads + 1);
  });

  it('hides the rows of a clear another device started, as soon as it hears of it', async () => {
    vi.useFakeTimers();
    const { fake, hintClear, rowIds } = await loaded({
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        [wireClear('APPLYING')],
        [wireClear('DONE', { revision: 2 })]
      ),
    });
    expect(rowIds()).toContain('document:doc-a#task');
    const refetches = fake.queries.length;

    hintClear(CLEAR_ID);
    await flush();

    expect(fake.reads.at(-1)).toEqual({
      name: 'NotificationInboxClears',
      variables: { clearId: CLEAR_ID },
    });
    expect(rowIds()).toEqual([
      'document:doc-a#top_level',
      'document:doc-b#top_level',
    ]);

    // It ends there: the inbox is read again here.
    hintClear(CLEAR_ID);
    await flush();
    expect(fake.queries.length).toBeGreaterThan(refetches);
  });

  it('finds a clear another device started even when its hint was missed', async () => {
    vi.useFakeTimers();
    const { rowIds } = await loaded({
      NotificationInboxClears: clearReads(
        // Nothing at work when the inbox opens.
        [],
        [wireClear('APPLYING')]
      ),
    });
    expect(rowIds()).toContain('document:doc-a#task');

    // No hint arrives; the inbox asks again on its own.
    await vi.advanceTimersByTimeAsync(15_000);

    expect(rowIds()).not.toContain('document:doc-a#task');
  });

  it('shows the rows again when another device undoes a clear', async () => {
    vi.useFakeTimers();
    const { hintClear, rowIds } = await loaded({
      NotificationInboxClears: clearReads(
        [wireClear('APPLYING')],
        [wireClear('UNDOING', { revision: 2 })]
      ),
    });
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    hintClear(CLEAR_ID);
    await flush();

    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('undoes a clear still at work and waits for the server to finish the undo', async () => {
    vi.useFakeTimers();
    const { feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('APPLYING') },
      },
      UndoNotificationInboxClear: {
        undoNotificationInboxClear: {
          clear: wireClear('UNDOING', { revision: 2 }),
        },
      },
      NotificationInboxClears: clearReads(
        [],
        [wireClear('UNDONE', { revision: 3 })]
      ),
    });
    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    expect(rowIds()).not.toContain('document:doc-a#task');

    let undone = false;
    fireAndForget(
      (async () => {
        await cleared.undo();
        undone = true;
      })(),
      'test'
    );
    await flush();
    // The rows are back before the server is done.
    expect(rowIds()).toContain('document:doc-a#task');
    expect(undone).toBe(false);

    await vi.advanceTimersByTimeAsync(2_000);
    expect(undone).toBe(true);
    // An undone clear is not announced as finished.
    expect(await cleared.finished).toBeUndefined();
  });

  it('shows the rows at once when the undo of a clear at work finishes in its reply', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('APPLYING') },
      },
      // The server stops the clear and finishes the undo before it replies.
      UndoNotificationInboxClear: {
        undoNotificationInboxClear: {
          clear: wireClear('UNDONE', { revision: 3 }),
        },
      },
    });
    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });
    fake.queries.at(-1)?.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#task');

    await cleared.undo();

    // Without waiting for a poll to notice the clear has ended.
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('keeps a clear whose reply was lost: the server has it', async () => {
    vi.useFakeTimers();
    const { feed, rowIds } = await loaded({
      // The mutation answers nothing, as a dropped connection leaves it.
      NotificationInboxClears: clearReads([], [wireClear('DONE')]),
    });

    const cleared = await feed.clear({ rowTypes: ['task'], unreadOnly: false });

    expect(cleared).toMatchObject({ count: 6, complete: true });
    expect(rowIds()).not.toContain('document:doc-a#task');
  });

  it('sends nothing when every kind is hidden', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();

    const cleared = await feed.clear({ rowTypes: [], unreadOnly: false });

    expect(cleared).toMatchObject({ count: 0, complete: true });
    expect(fake.mutations).toEqual([]);
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('shows the cleared rows again when the clear could not be started', async () => {
    vi.useFakeTimers();
    const { feed, rowIds } = await loaded();

    await expect(
      feed.clear({ rowTypes: ['task'], unreadOnly: false })
    ).rejects.toThrow();

    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('shows a done row again when a newer notification reopens it', async () => {
    vi.useFakeTimers();
    const { fake, feed, row, rowIds } = await loaded(doneResult);
    await feed.markDone([row('document:doc-a#task')]);

    const reopened = inboxEntry({
      docId: 'doc-a',
      sortAt: '2026-02-01T10:10:00Z',
      rows: [
        {
          id: 'document:doc-a#task',
          rowType: 'TASK',
          latestAt: '2026-02-01T10:10:00Z',
          revision: 'rev-newer',
        },
      ],
    });
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(reopened)],
    });
    await flush();

    expect(rowIds()).toEqual([
      'document:doc-a#task',
      'document:doc-b#top_level',
    ]);
  });

  it('undo restores the row in the place the server returns', async () => {
    vi.useFakeTimers();
    const { fake, feed, row, rowIds, restoreNotifications } = await loaded({
      ...doneResult,
      UndoNotificationInboxRowsDone: {
        undoNotificationInboxRowsDone: { patches: [upsertedPatch(docB)] },
      },
    });
    const done = await feed.markDone([row('document:doc-b#top_level')]);
    fake.subscriptions[0].next({
      notificationInboxUpdates: [removedPatch('document:doc-b')],
    });
    await flush();
    expect(rowIds()).not.toContain('document:doc-b#top_level');

    await done.undo();
    await flush();

    expect(fake.mutations[1]).toEqual({
      name: 'UndoNotificationInboxRowsDone',
      variables: { input: { undoToken: 'undo-1', scope: WIRE_SCOPE } },
    });
    expect(restoreNotifications).toHaveBeenCalled();
    expect(rowIds()).toContain('document:doc-b#top_level');
  });

  it('undoes into the filter showing now, not the one the done came from', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake, feed, row } = setup(
      {
        ...doneResult,
        UndoNotificationInboxRowsDone: {
          undoNotificationInboxRowsDone: { patches: [] },
        },
      },
      scope
    );
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();
    const done = await feed.markDone([row('document:doc-b#top_level')]);

    setScope({ rowTypes: ['email'] });
    await done.undo();

    expect(fake.mutations[1]).toEqual({
      name: 'UndoNotificationInboxRowsDone',
      variables: {
        input: { undoToken: 'undo-1', scope: { rowTypes: ['EMAIL'] } },
      },
    });
  });

  it('drops an undo’s patches when the filter changed while it was in flight', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    let answerUndo = (_answer: unknown) => {};
    const undoAnswer = new Promise((resolve) => {
      answerUndo = resolve;
    });
    const { fake, feed, row, rowIds } = setup(
      { ...doneResult, UndoNotificationInboxRowsDone: undoAnswer },
      scope
    );
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();
    const done = await feed.markDone([row('document:doc-b#top_level')]);

    const undoing = done.undo();
    setScope({ rowTypes: ['task'] });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA]));
    await flush();
    answerUndo({
      undoNotificationInboxRowsDone: { patches: [upsertedPatch(docC)] },
    });
    await undoing;
    await flush();

    expect(rowIds()).not.toContain('document:doc-c#top_level');
    expect(rowIds()).toContain('document:doc-a#task');
  });

  it('reads a row as seen at once and marks it seen by row', async () => {
    vi.useFakeTimers();
    const seenEntry = inboxEntry({
      docId: 'doc-a',
      sortAt: '2026-02-01T10:09:00Z',
      rows: [
        {
          id: 'document:doc-a#top_level',
          latestAt: '2026-02-01T10:09:00Z',
          unseen: false,
        },
      ],
    });
    const { fake, feed, row, revalidateNotifications } = await loaded({
      MarkNotificationInboxRowsSeen: {
        markNotificationInboxRowsSeen: { patches: [upsertedPatch(seenEntry)] },
      },
    });

    const seen = feed.markSeen([row('document:doc-a#top_level')]);
    expect(row('document:doc-a#top_level').unseen).toBe(false);
    await seen;
    await flush();

    expect(fake.mutations[0]).toEqual({
      name: 'MarkNotificationInboxRowsSeen',
      variables: {
        input: { rowIds: ['document:doc-a#top_level'], scope: WIRE_SCOPE },
      },
    });
    expect(revalidateNotifications).toHaveBeenCalled();
    expect(row('document:doc-a#top_level').unseen).toBe(false);
  });

  it('reads unread rows from the server under Unread, live changes too', async () => {
    vi.useFakeTimers();
    const { fake } = setup({}, () => ({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
      unreadOnly: true,
    }));
    await flush();

    const unreadScope = { rowTypes: [], unreadOnly: true };
    expect(fake.queries[0].variables).toEqual({
      input: { scope: unreadScope, limit: 50, cursor: null },
    });
    expect(fake.subscriptions[0].variables).toEqual({ scope: unreadScope });
  });

  it('keeps a row read here under Unread until the scope changes', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
      unreadOnly: true,
    });
    const { fake, feed, row, rowIds } = setup(
      {
        // Read, doc-b leaves the server's unread inbox.
        MarkNotificationInboxRowsSeen: {
          markNotificationInboxRowsSeen: {
            patches: [removedPatch(docB.groupId)],
          },
        },
      },
      scope
    );
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB]));
    await flush();

    await feed.markSeen([row('document:doc-b#top_level')]);
    await flush();
    expect(rowIds()).toContain('document:doc-b#top_level');
    expect(row('document:doc-b#top_level').unseen).toBe(false);

    setScope({ rowTypes: ALL_INBOX_ROW_TYPES, allKinds: true });
    await flush();
    setScope({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
      unreadOnly: true,
    });
    await flush();
    fake.queries.at(-1)?.resolve(inboxPage([docA]));
    await flush();
    expect(rowIds()).not.toContain('document:doc-b#top_level');
  });

  it('names every kind it clears, even when that is all of them', async () => {
    vi.useFakeTimers();
    const { fake, feed } = await loaded({
      ClearNotificationInbox: {
        clearNotificationInbox: { clear: wireClear('DONE') },
      },
    });

    await feed.clear({ rowTypes: ALL_INBOX_ROW_TYPES, unreadOnly: true });

    const input = fake.mutations[0].variables.input as {
      scope: { rowTypes: string[]; unreadOnly: boolean };
    };
    expect(input.scope.rowTypes).toHaveLength(ALL_INBOX_ROW_TYPES.length + 1);
    expect(input.scope.rowTypes).toEqual(
      expect.arrayContaining(['ACCESS_REQUESTED', 'PASSWORD_ACCESS_REQUESTED'])
    );
    expect(input.scope.unreadOnly).toBe(true);
  });

  it('reads the row as unseen again when marking it seen fails', async () => {
    vi.useFakeTimers();
    const { feed, row } = await loaded();

    await expect(
      feed.markSeen([row('document:doc-a#top_level')])
    ).rejects.toThrow();

    expect(row('document:doc-a#top_level').unseen).toBe(true);
  });
});

it('reactively removes gated cached rows without refetching or changing the ordinary rows', async () => {
  vi.useFakeTimers();
  const [visible, setVisible] = createSignal(false);
  const context = setup(
    {},
    undefined,
    (row) => row.content.entity.id !== 'doc-a' || visible()
  );
  await flush();
  context.fake.queries[0].resolve(inboxPage([docA, docB]));
  await flush();
  expect(context.rowIds()).toEqual(['document:doc-b#top_level']);
  setVisible(true);
  expect(context.rowIds()).toEqual([
    'document:doc-a#top_level',
    'document:doc-a#task',
    'document:doc-b#top_level',
  ]);
  setVisible(false);
  expect(context.rowIds()).toEqual(['document:doc-b#top_level']);
  expect(context.fake.queries).toHaveLength(1);
});
