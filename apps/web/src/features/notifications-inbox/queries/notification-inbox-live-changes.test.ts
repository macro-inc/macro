import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InboxScope } from '../context/notifications-inbox-context';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import {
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

describe('createNotificationInboxSource: live changes', () => {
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

  it('reads the inbox while a live change is stuck being written, and again once it is written', async () => {
    vi.useFakeTimers();
    const { fake, feed, rowIds } = await loaded();
    const write = fake.host.writeQuery;
    let release = () => {};
    // The cache takes the change's write and answers only much later.
    fake.host.writeQuery = (...args: Parameters<typeof write>) =>
      new Promise<Awaited<ReturnType<typeof write>>>((resolve) => {
        release = () => resolve(write(...args));
      });
    fake.subscriptions[0].next({
      notificationInboxUpdates: [upsertedPatch(docC)],
    });
    await flush();
    const reads = fake.queries.length;

    fireAndForget(feed.refresh(), 'test');
    await vi.advanceTimersByTimeAsync(10_000);
    expect(fake.queries.length).toBe(reads + 1);
    // Another device cleared doc A meanwhile.
    fake.queries[reads].resolve(inboxPage([docC, docB]));
    await flush();
    expect(rowIds()).not.toContain('document:doc-a#top_level');

    // The late write puts back the pages it read before that read, so the
    // inbox is read again.
    release();
    await flush();
    expect(fake.queries.length).toBe(reads + 2);
    fake.queries[reads + 1].resolve(inboxPage([docC, docB]));
    await flush();
    expect(rowIds()).toEqual([
      'document:doc-c#top_level',
      'document:doc-b#top_level',
    ]);
  });
});
