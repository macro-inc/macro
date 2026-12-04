import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InboxScope } from '../context/notifications-inbox-context';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import {
  disposeSources,
  docA,
  docB,
  docC,
  doneResult,
  flush,
  loaded,
  setup,
  WIRE_SCOPE,
  wireClear,
} from '../tests/inbox-source';
import {
  inboxEntry,
  inboxPage,
  removedPatch,
  upsertedPatch,
} from '../tests/wire';

// Row mapping imports allBlocks, which loads every block module; one of them
// opens a websocket that jsdom rejects after the test ends.
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: () => 'Untitled',
  itemToSafeName: (item: { name?: string }) => item.name ?? 'Untitled',
}));
vi.mock('uuid', () => ({ v7: () => '0193b1ea-a542-7589-893b-2b4a509c1e76' }));

afterEach(disposeSources);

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

  it('shows nothing and stops reads when None replaces a loaded or pending scope', async () => {
    vi.useFakeTimers();
    const [scope, setScope] = createSignal<InboxScope>({
      rowTypes: ALL_INBOX_ROW_TYPES,
      allKinds: true,
    });
    const { fake, feed, rowIds } = setup({}, scope);
    await flush();
    fake.queries[0].resolve(inboxPage([docA, docB], 'next'));
    await flush();
    expect(rowIds()).toHaveLength(3);
    setScope({ rowTypes: [] });
    await flush();
    expect(rowIds()).toEqual([]);
    expect(feed.hasMore()).toBe(false);
    await feed.loadMore();
    expect(fake.queries).toHaveLength(1);
    setScope({ rowTypes: ['email'] });
    await flush();
    const pending = fake.queries.at(-1)!;
    setScope({ rowTypes: [] });
    pending.resolve(inboxPage([docB]));
    await flush();
    expect(rowIds()).toEqual([]);
    expect(feed.isLoading()).toBe(false);
    const reads = fake.queries.length;
    await feed.clear({ rowTypes: [], unreadOnly: false });
    expect(fake.mutations).toHaveLength(0);
    expect(fake.queries).toHaveLength(reads);
    setScope({ rowTypes: ALL_INBOX_ROW_TYPES, allKinds: true });
    await flush();
    fake.queries.at(-1)!.resolve(inboxPage([docA, docB]));
    await flush();
    expect(rowIds()).toHaveLength(3);
  });

  it.each([500, 1000])(
    'bounds filtered reads with %i available entries',
    async (size) => {
      vi.useFakeTimers();
      const [scope, setScope] = createSignal<InboxScope>({
        rowTypes: ['discussion_messages'],
      });
      const { fake, feed } = setup({}, scope);
      const cacheReads = vi.spyOn(fake.host, 'readQuery');
      const entries = Array.from({ length: size }, (_, index) =>
        inboxEntry({
          docId: `cost-${index}`,
          sortAt: new Date(Date.UTC(2026, 0, 1) - index * 1000).toISOString(),
          rows: [
            {
              id: `document:cost-${index}#top_level`,
              latestAt: new Date(
                Date.UTC(2026, 0, 1) - index * 1000
              ).toISOString(),
            },
          ],
        })
      );
      await flush();
      expect(fake.queries).toHaveLength(1);
      expect(fake.queries[0].variables).toEqual({
        input: {
          scope: { rowTypes: ['DISCUSSION_MESSAGES'] },
          limit: 50,
          cursor: null,
        },
      });
      fake.queries[0].resolve(inboxPage(entries.slice(0, 50), 'next'));
      await flush();
      expect(feed.rows()).toHaveLength(50);
      cacheReads.mockClear();
      await fake.host.writeQuery({
        query: 'query Other { other }',
        variables: { other: true },
        generation: 'test',
        data: { other: entries.at(-1) },
      });
      await flush();
      expect(cacheReads).toHaveBeenCalledTimes(0);
      fake.subscriptions[0].next({
        notificationInboxUpdates: [upsertedPatch(entries[0])],
      });
      await flush();
      expect(cacheReads).toHaveBeenCalledTimes(1);
      expect(fake.queries).toHaveLength(1);
      expect(feed.rows()).toHaveLength(50);
      setScope({ rowTypes: [] });
      await flush();
      expect(feed.rows()).toEqual([]);
      expect(fake.queries).toHaveLength(1);
      cacheReads.mockRestore();
    }
  );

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

  it('marks a row seen without reading it as seen when asked not to show it', async () => {
    vi.useFakeTimers();
    const { fake, feed, row } = await loaded({
      MarkNotificationInboxRowsSeen: {
        markNotificationInboxRowsSeen: { patches: [] },
      },
    });

    const seen = feed.markSeen([row('document:doc-a#top_level')], {
      showSeen: false,
    });
    expect(row('document:doc-a#top_level').unseen).toBe(true);
    await seen;
    await flush();

    expect(fake.mutations[0]).toEqual({
      name: 'MarkNotificationInboxRowsSeen',
      variables: {
        input: { rowIds: ['document:doc-a#top_level'], scope: WIRE_SCOPE },
      },
    });
    expect(row('document:doc-a#top_level').unseen).toBe(true);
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
    // Passwords requests add a kind; CRM email sharing is cleared as email.
    expect(input.scope.rowTypes).toHaveLength(ALL_INBOX_ROW_TYPES.length);
    expect(input.scope.rowTypes).toEqual(
      expect.arrayContaining(['ACCESS_REQUESTED', 'PASSWORD_ACCESS_REQUESTED'])
    );
    expect(input.scope.rowTypes).not.toContain('CRM_EMAIL_SHARING_CHANGED');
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
