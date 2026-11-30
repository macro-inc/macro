import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InboxScope } from '../context/notifications-inbox-context';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import {
  CLEAR_ID,
  clearReads,
  disposeSources,
  docA,
  docB,
  docC,
  flush,
  loaded,
  setup,
  watchRowIds,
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

describe('createNotificationInboxSource: Clear all', () => {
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
});
