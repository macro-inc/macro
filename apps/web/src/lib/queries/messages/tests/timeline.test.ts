/**
 * @vitest-environment jsdom
 */

import { ThrownResultError } from '@core/util/result';
import type {
  Message as EntityMessage,
  MessageCursor,
  MessageListItem,
  MessageParent,
  MessageTimelineEntry,
  TimelineActivity,
} from '@service-storage/messages';
import { render } from '@solidjs/testing-library';
import {
  InfiniteQueryObserver,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { createComponent, createRoot } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  timeline: vi.fn(),
  get: vi.fn(),
  track: vi.fn(),
}));

let testQueryClient: QueryClient;

vi.mock('../../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

vi.mock('@service-storage/messages', () => ({
  entityMessagesClient: { timeline: mocks.timeline, get: mocks.get },
}));

vi.mock('@app/lib/analytics', () => ({
  analytics: {
    track: mocks.track,
  },
}));

vi.mock('../subscription', () => ({
  useMessageSubscription: () => {},
}));

import { useMessageLink } from '../document-messages';
import { normalizeChannelMessageSender } from '../message-sender';
import {
  buildMessageIndex,
  createMessageIndex,
  findTopLevelMessageSnapshotInMessageTimeline,
  getMessageTimelineQueryKey,
  insertActivitiesIntoMessageTimeline,
  isMissingMessageError,
  type MessageTimelineData,
  mergeCatchUpPage,
  messageTimelineQueryOptions,
  removeTopLevelMessageFromMessageTimeline,
  restoreTopLevelMessageInMessageTimeline,
} from '../timeline';
import {
  hasTimelineRoot,
  reconcileTimelineEntries,
  resolveTimelineMessageLink,
  resolveUnanchoredDiscussionTarget,
  timelineEntryKey,
  timelineMessages,
} from '../timeline-entries';

const parent: MessageParent = { type: 'channel', id: 'channel-1' };
const document: MessageParent = { type: 'document', id: 'document-1' };

function createMessage(
  id: string,
  createdAt: string,
  overrides: Partial<MessageListItem> = {}
): MessageListItem {
  return normalizeChannelMessageSender({
    id,
    parent,
    thread_id: null,
    sender_id: 'user-1',
    mentions: [],
    content: `Message ${id}`,
    created_at: createdAt,
    updated_at: createdAt,
    deleted_at: undefined,
    edited_at: undefined,
    attachments: [],
    reactions: [],
    state: {
      root_id: id,
      user_id: 'user-1',
      resolved: false,
      anchor: null,
      created_at: createdAt,
      updated_at: createdAt,
    },
    thread: {
      preview: [],
      reply_count: 0,
      latest_reply_at: null,
    },
    ...overrides,
  });
}

const entries = (items: MessageListItem[]): MessageTimelineEntry[] =>
  items.map((message) => ({ type: 'message', message }));
const ids = (page: { entries: MessageTimelineEntry[] }) =>
  timelineMessages(page).map((item) => item.id);

const cursor = (id: string, createdAt: string): MessageCursor => ({
  id,
  created_at: createdAt,
});
const cachedNext = cursor('cached-next', '2026-09-10T12:00:00Z');

function seedLatestCache(
  items: MessageListItem[],
  extras?: {
    nextCursor?: MessageCursor | null;
    previousCursor?: MessageCursor | null;
    pageParam?: {
      next_cursor: MessageCursor | null;
      previous_cursor: MessageCursor | null;
    };
  }
) {
  const data: MessageTimelineData = {
    pages: [
      {
        entries: entries(items),
        next_cursor: extras?.nextCursor ?? cachedNext,
        previous_cursor: extras?.previousCursor ?? null,
      },
    ],
    pageParams: [extras?.pageParam ?? null],
  };
  testQueryClient.setQueryData(
    getMessageTimelineQueryKey(items[0]?.parent ?? parent, null),
    data
  );
}

function fullPage(
  items: MessageListItem[] = [createMessage('full-1', '2026-09-10T14:00:00Z')]
) {
  return {
    entries: entries(items),
    next_cursor: null,
    previous_cursor: null,
  };
}

const fullSelection = {
  limit: 50,
  cursor: undefined,
  direction: 'older',
  around: null,
  include_deleted_threads: false,
};

function resultError(code: string) {
  return new ThrownResultError([{ code, message: code }]);
}

beforeEach(() => {
  testQueryClient = new QueryClient();
  mocks.timeline.mockReset();
  mocks.get.mockReset();
  mocks.track.mockReset();
});

afterEach(() => {
  testQueryClient.clear();
});

describe('messageTimelineQueryOptions', () => {
  it.each(['NOT_FOUND', 'GONE'] as const)(
    'throws missing load-around messages without retrying them for %s',
    async (code) => {
      mocks.timeline.mockRejectedValueOnce(resultError(code));

      const options = messageTimelineQueryOptions(parent, 'message-missing');

      let error: unknown;
      try {
        await options.queryFn({ pageParam: null });
      } catch (err) {
        error = err;
      }

      if (!(error instanceof Error)) {
        throw new Error('Expected queryFn to throw an Error');
      }

      expect(error).toBeInstanceOf(ThrownResultError);
      expect(isMissingMessageError(error)).toBe(true);
      expect(options.retry(0, error)).toBe(false);
      expect(mocks.timeline).toHaveBeenCalledTimes(1);
      expect(mocks.timeline).toHaveBeenCalledWith(parent, {
        ...fullSelection,
        around: 'message-missing',
      });
    }
  );

  it('preserves the default single retry for other errors', () => {
    const options = messageTimelineQueryOptions(parent, null);

    expect(options.retry(0, new Error('network'))).toBe(true);
    expect(options.retry(1, new Error('network'))).toBe(false);
  });

  it('first load without cache uses the full timeline', async () => {
    const page = fullPage();
    mocks.timeline.mockResolvedValueOnce(page);

    const result = await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenCalledTimes(1);
    expect(mocks.timeline).toHaveBeenCalledWith(parent, fullSelection);
    expect(ids(result)).toEqual(['full-1']);
    expect(mocks.track).toHaveBeenCalledWith('channel_messages_load', {
      channelId: 'channel-1',
      path: 'full',
      reason: 'no_cache',
    });
  });

  it('document timelines include whole-thread tombstones and report nothing', async () => {
    mocks.timeline.mockResolvedValueOnce(fullPage());

    await messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenCalledWith(document, {
      ...fullSelection,
      include_deleted_threads: true,
    });
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('rejoining a project replaces cached roots so missed edits and deletions recover', async () => {
    const project: MessageParent = { type: 'initiative', id: 'project-1' };
    const old = createMessage('old', '2026-09-10T12:00:00Z', {
      parent: project,
    });
    const deleted = createMessage('deleted', '2026-09-10T13:00:00Z', {
      parent: project,
    });
    testQueryClient.setQueryData<MessageTimelineData>(
      getMessageTimelineQueryKey(project, null),
      { pages: [fullPage([deleted, old])], pageParams: [null] }
    );
    mocks.timeline.mockResolvedValueOnce(
      fullPage([{ ...old, content: 'Edited while disconnected' }])
    );

    const result = await messageTimelineQueryOptions(project, null).queryFn({
      pageParam: null,
    });

    expect(timelineMessages(result).map((item) => item.content)).toEqual([
      'Edited while disconnected',
    ]);
    expect(mocks.timeline).toHaveBeenCalledWith(project, fullSelection);
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('recovers missed replies, reactions, edits, and deletions on cached channel roots', async () => {
    const root = createMessage('root', '2026-09-10T13:19:00Z');
    const deleted = createMessage('deleted', '2026-09-10T13:18:00Z');
    const reply = createMessage('reply', '2026-09-10T13:20:00Z', {
      thread_id: root.id,
      content: 'Posted while disconnected',
    });
    const refreshed = {
      ...root,
      content: 'Edited while disconnected',
      reactions: [{ emoji: '❤️', users: ['user-2'] }],
      thread: {
        reply_count: 1,
        preview: [reply],
        latest_reply_at: reply.created_at,
      },
    };
    seedLatestCache([root, deleted]);
    // A created-at delta is empty: only an existing root changed.
    mocks.timeline.mockImplementation(async (_parent, selection) =>
      fullPage(selection.cursor ? [] : [refreshed])
    );

    const result = await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });

    expect(timelineMessages(result)).toEqual([refreshed]);
    expect(mocks.timeline).toHaveBeenCalledOnce();
    expect(mocks.timeline).toHaveBeenCalledWith(parent, fullSelection);
  });

  it('document catch-up still fetches only roots newer than the newest cached root', async () => {
    const older = createMessage('msg-older', '2026-09-10T13:19:00.123456Z', {
      parent: document,
    });
    const newer = createMessage('msg-newer', '2026-09-10T13:19:00.123457Z', {
      parent: document,
    });
    seedLatestCache([older, newer]);
    const deltaItem = createMessage(
      'msg-delta',
      '2026-09-10T13:20:00.000000Z',
      {
        parent: document,
      }
    );
    mocks.timeline.mockResolvedValueOnce({
      entries: entries([deltaItem]),
      next_cursor: cursor('msg-delta', '2026-09-10T13:20:00.000000Z'),
      previous_cursor: null,
    });

    const result = await messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenCalledTimes(1);
    expect(mocks.timeline).toHaveBeenCalledWith(document, {
      cursor: { created_at: '2026-09-10T13:19:00.123457Z', id: 'msg-newer' },
      direction: 'newer',
      limit: 50,
      include_deleted_threads: true,
    });
    expect(ids(result)).toEqual(['msg-delta', 'msg-newer', 'msg-older']);
    expect(result.next_cursor).toEqual(cachedNext);
    expect(result.previous_cursor).toBeNull();
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('document catch-up breaks created_at ties with the larger root id', async () => {
    const time = '2026-09-10T13:19:00.000000Z';
    seedLatestCache([
      createMessage('msg-a', time, { parent: document }),
      createMessage('msg-b', time, { parent: document }),
    ]);
    mocks.timeline.mockResolvedValueOnce({
      entries: [],
      next_cursor: null,
      previous_cursor: null,
    });

    await messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenCalledWith(
      document,
      expect.objectContaining({ cursor: { created_at: time, id: 'msg-b' } })
    );
  });

  it('document delta overflow falls back to the full timeline', async () => {
    seedLatestCache([
      createMessage('msg-1', '2026-09-10T13:19:00.123456Z', {
        parent: document,
      }),
    ]);
    mocks.timeline.mockResolvedValueOnce({
      entries: entries(
        Array.from({ length: 50 }, (_, i) =>
          createMessage(`delta-${i}`, '2026-09-10T13:20:00Z')
        )
      ),
      next_cursor: cursor('delta-49', '2026-09-10T13:20:00Z'),
      previous_cursor: cursor('delta-0', '2026-09-10T13:20:00Z'),
    });
    const page = fullPage();
    mocks.timeline.mockResolvedValueOnce(page);

    const result = await messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenLastCalledWith(document, {
      ...fullSelection,
      include_deleted_threads: true,
    });
    expect(ids(result)).toEqual(['full-1']);
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('cache away from latest uses the full timeline', async () => {
    const page = fullPage();
    mocks.timeline.mockResolvedValue(page);

    seedLatestCache([createMessage('msg-1', '2026-09-10T13:19:00Z')], {
      pageParam: {
        next_cursor: cursor('older', '2026-09-10T13:00:00Z'),
        previous_cursor: null,
      },
    });
    await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });
    expect(mocks.timeline).toHaveBeenCalledWith(parent, fullSelection);
    expect(mocks.track).toHaveBeenCalledWith('channel_messages_load', {
      channelId: 'channel-1',
      path: 'full',
      reason: 'cache_not_at_latest',
    });

    mocks.track.mockClear();
    mocks.timeline.mockClear();
    seedLatestCache([createMessage('msg-1', '2026-09-10T13:19:00Z')], {
      previousCursor: cursor('newer', '2026-09-10T13:30:00Z'),
    });
    await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });
    expect(mocks.timeline).toHaveBeenCalledTimes(1);
    expect(mocks.timeline).toHaveBeenCalledWith(parent, fullSelection);
    expect(mocks.track).toHaveBeenCalledWith('channel_messages_load', {
      channelId: 'channel-1',
      path: 'full',
      reason: 'cache_not_at_latest',
    });
  });

  it('load-around stays on the full timeline', async () => {
    seedLatestCache([createMessage('msg-1', '2026-09-10T13:19:00Z')]);
    mocks.timeline.mockResolvedValueOnce(fullPage());

    await messageTimelineQueryOptions(parent, 'message-42').queryFn({
      pageParam: null,
    });

    expect(mocks.timeline).toHaveBeenCalledTimes(1);
    expect(mocks.timeline).toHaveBeenCalledWith(parent, {
      ...fullSelection,
      around: 'message-42',
    });
    expect(mocks.track).toHaveBeenCalledWith('channel_messages_load', {
      channelId: 'channel-1',
      path: 'full',
      reason: 'load_around',
    });
  });

  it('document catch-up failure falls back except on auth errors', async () => {
    seedLatestCache([
      createMessage('msg-1', '2026-09-10T13:19:00.123456Z', {
        parent: document,
      }),
    ]);
    mocks.timeline.mockRejectedValueOnce(resultError('INTERNAL'));
    mocks.timeline.mockResolvedValueOnce(fullPage());

    const result = await messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });

    expect(ids(result)).toEqual(['full-1']);
    expect(mocks.timeline).toHaveBeenCalledTimes(2);
    expect(mocks.track).not.toHaveBeenCalled();

    mocks.timeline.mockClear();
    mocks.track.mockClear();
    mocks.timeline.mockRejectedValueOnce(resultError('UNAUTHORIZED'));

    await expect(
      messageTimelineQueryOptions(document, null).queryFn({
        pageParam: null,
      })
    ).rejects.toBeInstanceOf(ThrownResultError);
    expect(mocks.timeline).toHaveBeenCalledTimes(1);
  });

  it('revalidates a channel whose latest messages are cached', async () => {
    seedLatestCache([createMessage('msg-1', '2026-09-10T13:19:00.123456Z')]);
    mocks.timeline.mockResolvedValueOnce({
      entries: entries([createMessage('msg-delta', '2026-09-10T13:20:00Z')]),
      next_cursor: null,
      previous_cursor: null,
    });

    await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });

    expect(mocks.track).toHaveBeenCalledWith('channel_messages_load', {
      channelId: 'channel-1',
      path: 'full',
      reason: 'revalidate',
    });
  });

  it('document catch-up retains a root posted while its request was in flight', async () => {
    const cached = createMessage('msg-1', '2026-09-10T13:19:00.123456Z', {
      parent: document,
    });
    seedLatestCache([cached]);
    let releaseCatchUp!: () => void;
    const holdCatchUp = new Promise<void>((resolve) => {
      releaseCatchUp = resolve;
    });
    mocks.timeline.mockImplementationOnce(async () => {
      await holdCatchUp;
      return {
        entries: entries([
          createMessage('msg-delta', '2026-09-10T13:20:00.000000Z'),
          cached,
        ]),
        next_cursor: null,
        previous_cursor: null,
      };
    });

    const pending = messageTimelineQueryOptions(document, null).queryFn({
      pageParam: null,
    });
    await Promise.resolve();
    seedLatestCache([
      createMessage('msg-live', '2026-09-10T13:21:00.000000Z', {
        parent: document,
        content: 'from websocket',
      }),
      cached,
    ]);
    releaseCatchUp();

    const result = await pending;
    expect(ids(result)).toEqual(['msg-live', 'msg-delta', 'msg-1']);
    expect(timelineMessages(result)[0]?.content).toBe('from websocket');
  });

  it('revalidates every loaded channel page using the refreshed pagination cursor', async () => {
    const newest = createMessage('newest', '2026-09-10T14:00:00Z');
    const oldest = createMessage('oldest', '2026-09-10T12:00:00Z');
    const deleted = createMessage('deleted', '2026-09-10T11:00:00Z');
    const next = cursor(newest.id, newest.created_at);
    const options = messageTimelineQueryOptions(parent, null);
    testQueryClient.setQueryData<MessageTimelineData>(options.queryKey, {
      pages: [
        { ...fullPage([newest]), next_cursor: next },
        fullPage([oldest, deleted]),
      ],
      pageParams: [null, { next_cursor: next, previous_cursor: null }],
    });
    const observer = new InfiniteQueryObserver(testQueryClient, options);
    const refreshedNext = cursor('page-boundary', '2026-09-10T13:00:00Z');
    mocks.timeline
      .mockResolvedValueOnce({
        ...fullPage([newest]),
        next_cursor: refreshedNext,
      })
      .mockResolvedValueOnce(
        fullPage([{ ...oldest, content: 'Edited while disconnected' }])
      );

    await testQueryClient.invalidateQueries({
      queryKey: options.queryKey,
      refetchType: 'all',
    });

    expect(mocks.timeline).toHaveBeenCalledTimes(2);
    expect(mocks.timeline).toHaveBeenNthCalledWith(1, parent, fullSelection);
    expect(mocks.timeline).toHaveBeenNthCalledWith(2, parent, {
      ...fullSelection,
      limit: 100,
      cursor: refreshedNext,
    });
    const data = testQueryClient.getQueryData<MessageTimelineData>(
      options.queryKey
    );
    expect(
      data?.pages.flatMap(timelineMessages).map((item) => item.content)
    ).toEqual([newest.content, 'Edited while disconnected']);
    observer.destroy();
  });

  it.each(['INTERNAL', 'UNAUTHORIZED', 'FORBIDDEN'])(
    'keeps cached channel messages after a failed revalidation: %s',
    async (code) => {
      const root = createMessage('root', '2026-09-10T13:19:00Z');
      seedLatestCache([root]);
      const options = messageTimelineQueryOptions(parent, null);
      const observer = new InfiniteQueryObserver(testQueryClient, {
        ...options,
        retryDelay: 0,
      });
      mocks.timeline.mockRejectedValue(resultError(code));

      await testQueryClient.refetchQueries({ queryKey: options.queryKey });

      expect(
        testQueryClient.getQueryData<MessageTimelineData>(options.queryKey)
          ?.pages[0].entries
      ).toEqual(entries([root]));
      expect(
        testQueryClient.getQueryState(options.queryKey)?.error
      ).toBeInstanceOf(ThrownResultError);
      expect(mocks.timeline).toHaveBeenCalledTimes(code === 'INTERNAL' ? 2 : 1);
      observer.destroy();
    }
  );

  it('later pages keep using the full timeline without an event', async () => {
    mocks.timeline.mockResolvedValueOnce(fullPage());
    const older = cursor('page-2', '2026-09-10T12:00:00Z');

    await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: { next_cursor: older, previous_cursor: null },
    });

    expect(mocks.timeline).toHaveBeenCalledWith(parent, {
      limit: 100,
      cursor: older,
      direction: 'older',
      around: null,
      include_deleted_threads: false,
    });
    expect(mocks.track).not.toHaveBeenCalled();
  });

  it('newer pages page forward from the previous cursor', async () => {
    mocks.timeline.mockResolvedValueOnce(fullPage());
    const newer = cursor('page-0', '2026-09-10T15:00:00Z');

    await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: { next_cursor: null, previous_cursor: newer },
    });

    expect(mocks.timeline).toHaveBeenCalledWith(parent, {
      limit: 100,
      cursor: newer,
      direction: 'newer',
      around: null,
      include_deleted_threads: false,
    });
  });
});

describe('mergeCatchUpPage', () => {
  it('merge drops duplicates by id', () => {
    const cached = createMessage('msg-1', '2026-09-10T13:19:00Z');
    const deltaDup = createMessage('msg-1', '2026-09-10T13:19:00Z', {
      content: 'from delta',
    });
    const deltaNew = createMessage('msg-2', '2026-09-10T13:20:00Z');
    const merged = mergeCatchUpPage(
      {
        entries: entries([deltaNew, deltaDup]),
        next_cursor: cursor('ignore-me', '2026-09-10T13:19:00Z'),
        previous_cursor: cursor('also-ignore', '2026-09-10T13:20:00Z'),
      },
      {
        entries: entries([cached]),
        next_cursor: cachedNext,
        previous_cursor: cursor('cached-prev', '2026-09-10T13:30:00Z'),
      }
    );

    expect(ids(merged)).toEqual(['msg-2', 'msg-1']);
    expect(timelineMessages(merged)[1]?.content).toBe('from delta');
    expect(merged.next_cursor).toEqual(cachedNext);
    expect(merged.previous_cursor).toBeNull();
  });

  it('keeps a newer live insert ahead of older delta rows', () => {
    const cached = createMessage('msg-1', '2026-09-10T13:19:00Z');
    const live = createMessage('msg-live', '2026-09-10T13:21:00Z');
    const delta = createMessage('msg-delta', '2026-09-10T13:20:00Z');
    const merged = mergeCatchUpPage(
      {
        entries: entries([delta]),
        next_cursor: null,
        previous_cursor: null,
      },
      {
        entries: entries([live, cached]),
        next_cursor: cachedNext,
        previous_cursor: null,
      }
    );

    expect(ids(merged)).toEqual(['msg-live', 'msg-delta', 'msg-1']);
  });
});

describe('channel activity entries', () => {
  const activity = (id: string, occurredAt: string): TimelineActivity => ({
    id,
    actor_id: 'user-1',
    action: 'renamed',
    occurred_at: occurredAt,
    payload: { to: 'Planning' },
  });
  const keys = (page: { entries: MessageTimelineEntry[] }) =>
    page.entries.map(timelineEntryKey);

  function mixedPage(): MessageTimelineData {
    return {
      pages: [
        {
          entries: [
            {
              type: 'activity',
              activity: activity('shared-id', '2026-09-10T15:00:00Z'),
            },
            {
              type: 'message',
              message: createMessage('shared-id', '2026-09-10T14:00:00Z'),
            },
            {
              type: 'activity',
              activity: activity('older', '2026-09-10T13:00:00Z'),
            },
          ],
          next_cursor: cachedNext,
          previous_cursor: null,
        },
      ],
      pageParams: [null],
    };
  }

  it('channel revalidation includes activity and refreshed roots', async () => {
    const cached = createMessage('msg-1', '2026-09-10T13:19:00Z');
    seedLatestCache([cached]);
    mocks.timeline.mockResolvedValueOnce({
      entries: [
        { type: 'activity', activity: activity('a', '2026-09-10T13:20:00Z') },
        { type: 'message', message: cached },
      ],
      next_cursor: null,
      previous_cursor: null,
    });

    const result = await messageTimelineQueryOptions(parent, null).queryFn({
      pageParam: null,
    });

    expect(keys(result)).toEqual(['activity:a', 'msg-1']);
  });

  it('indexes a call row as a message people can reply to but not select', () => {
    const call = createMessage('call', '2026-09-10T14:00:00Z');
    const index = buildMessageIndex([
      {
        entries: [{ type: 'call', message: call, status: { state: 'live' } }],
        next_cursor: null,
        previous_cursor: null,
      },
    ]);

    expect(index.entryKeys).toEqual(['call']);
    expect(index.keys).toEqual([]);
    expect(index.byId.get('call')).toBe(call);
    expect(index.callStatusByKey.get('call')).toEqual({ state: 'live' });
  });

  it('indexes rows oldest first and keeps activity out of message keys', () => {
    createRoot((dispose) => {
      const data = mixedPage();
      const index = createMessageIndex(() => data);
      expect(index.entryKeys).toEqual([
        'activity:older',
        'shared-id',
        'activity:shared-id',
      ]);
      expect(index.keys).toEqual(['shared-id']);
      expect(index.byId.get('shared-id')?.content).toBe('Message shared-id');
      expect(index.activityByKey.get('activity:older')?.id).toBe('older');
      dispose();
    });
  });

  it('re-indexing reordered rows never writes into cached entries', () => {
    const [m, n, b] = entries([
      createMessage('m', '2026-09-10T15:00:00Z'),
      createMessage('n', '2026-09-10T14:00:00Z'),
      createMessage('b', '2026-09-10T16:00:00Z'),
    ]);
    const page = (pageEntries: MessageTimelineEntry[]) => [
      { entries: pageEntries, next_cursor: null, previous_cursor: null },
    ];
    // The same store update createMessageIndex applies on every cache change.
    const [index, setIndex] = createStore(buildMessageIndex(page([m, n])));
    expect(index.entryKeys).toEqual(['n', 'm']);
    // Cache updaters copy the entries array but keep its entry objects. Here a
    // page left out of order gains a row, so surviving entries shift while
    // another is inserted.
    setIndex(reconcile(buildMessageIndex(page([b, n, m]))));
    expect(index.entryKeys).toEqual(['m', 'n', 'b']);
    expect([m, n, b].map(timelineEntryKey)).toEqual(['m', 'n', 'b']);
    expect(index.byId.get('n')?.content).toBe('Message n');
  });

  it('keeps an entry type from a newer server instead of throwing', () => {
    const message: MessageTimelineEntry = {
      type: 'message',
      message: createMessage('m', '2026-09-10T15:00:00Z'),
    };
    const fromNewerServer = JSON.parse('{"type":"poll","poll":{"id":"p"}}');

    expect(timelineEntryKey(fromNewerServer)).toBe(
      '{"type":"poll","poll":{"id":"p"}}'
    );
    const merged = reconcileTimelineEntries([message], [fromNewerServer]);
    expect(merged).toHaveLength(2);
    expect(merged).toContain(fromNewerServer);
  });

  it('keeps activity in place through message removal and rollback', () => {
    const data = mixedPage();
    testQueryClient.setQueryData(getMessageTimelineQueryKey(parent), data);
    const snapshot = findTopLevelMessageSnapshotInMessageTimeline(
      parent,
      'shared-id'
    )!;
    const removed = removeTopLevelMessageFromMessageTimeline(data, 'shared-id');
    expect(keys(removed!.pages[0])).toEqual([
      'activity:shared-id',
      'activity:older',
    ]);
    expect(restoreTopLevelMessageInMessageTimeline(removed, snapshot)).toEqual(
      data
    );
  });

  it('inserts live activity by position within the loaded span only', () => {
    const data: MessageTimelineData = {
      pages: [
        {
          entries: entries([createMessage('newest', '2026-09-10T16:00:00Z')]),
          next_cursor: cursor('newest', '2026-09-10T16:00:00Z'),
          previous_cursor: null,
        },
        mixedPage().pages[0],
      ],
      pageParams: [null, null],
    };

    const inserted = insertActivitiesIntoMessageTimeline(data, [
      activity('between', '2026-09-10T14:30:00Z'),
      // Older than every loaded page: it arrives with its own page later.
      activity('unloaded', '2026-09-10T11:00:00Z'),
    ]);

    expect(inserted!.pages.map(keys)).toEqual([
      ['newest'],
      ['activity:shared-id', 'activity:between', 'shared-id', 'activity:older'],
    ]);
    expect(
      insertActivitiesIntoMessageTimeline(inserted, [
        activity('between', '2026-09-10T14:30:00Z'),
      ])
    ).toEqual(inserted);
  });
});

describe('timeline link and discussion target resolution', () => {
  function createReply(
    id: string,
    threadId: string,
    createdAt: string,
    overrides: Partial<EntityMessage> = {}
  ): EntityMessage {
    return {
      id,
      parent: document,
      thread_id: threadId,
      sender_id: 'user-2',
      mentions: [],
      content: `Reply ${id}`,
      created_at: createdAt,
      updated_at: createdAt,
      attachments: [],
      reactions: [],
      ...overrides,
    };
  }

  it('resolves roots and preview replies from loaded timeline pages, falling back to root for tombstoned replies and skipping numeric legacy ids', () => {
    const root = createMessage('root-1', '2026-09-10T12:00:00Z', {
      parent: document,
      thread: {
        reply_count: 2,
        preview: [
          createReply('live-reply', 'root-1', '2026-09-10T12:01:00Z'),
          createReply('deleted-reply', 'root-1', '2026-09-10T12:02:00Z', {
            deleted_at: '2026-09-10T12:03:00Z',
          }),
        ],
        latest_reply_at: '2026-09-10T12:02:00Z',
      },
    });
    const pages = [fullPage([root])];

    expect(hasTimelineRoot(pages, 'root-1')).toBe(true);
    expect(hasTimelineRoot(pages, 'missing-root')).toBe(false);
    expect(resolveTimelineMessageLink(pages, 'root-1')).toEqual({
      rootId: 'root-1',
      messageId: 'root-1',
    });
    expect(resolveTimelineMessageLink(pages, 'live-reply')).toEqual({
      rootId: 'root-1',
      messageId: 'live-reply',
    });
    expect(resolveTimelineMessageLink(pages, 'deleted-reply')).toEqual({
      rootId: 'root-1',
      messageId: 'root-1',
    });
    expect(resolveTimelineMessageLink(pages, '12345')).toBeUndefined();
    expect(resolveTimelineMessageLink(pages, 'unloaded-reply')).toBeUndefined();
  });

  it('targets only unanchored discussion roots once roots are loaded', () => {
    const unanchored = createMessage(
      'unanchored-root',
      '2026-09-10T12:00:00Z',
      {
        parent: document,
      }
    );
    const anchored = createMessage('anchored-root', '2026-09-10T12:05:00Z', {
      parent: document,
      state: {
        root_id: 'anchored-root',
        user_id: 'user-1',
        resolved: false,
        anchor: { type: 'markdown', mark_id: 'mark-1' },
        created_at: '2026-09-10T12:05:00Z',
        updated_at: '2026-09-10T12:05:00Z',
      },
    });

    expect(
      resolveUnanchoredDiscussionTarget(
        undefined,
        'unanchored-root',
        'unanchored-root'
      )
    ).toBeNull();
    expect(
      resolveUnanchoredDiscussionTarget(
        [unanchored, anchored],
        'unanchored-root',
        'reply-1'
      )
    ).toBe('reply-1');
    expect(
      resolveUnanchoredDiscussionTarget(
        [unanchored, anchored],
        'anchored-root',
        'anchored-root'
      )
    ).toBeNull();
  });

  it('useMessageLink falls back from loadedThreads to cached latest timeline pages and lets fresh item data override stale preview replies', () => {
    const cachedRoot = createMessage('cached-root', '2026-09-10T12:00:00Z', {
      parent: document,
      thread: {
        reply_count: 1,
        preview: [
          createReply('preview-reply', 'cached-root', '2026-09-10T12:01:00Z'),
        ],
        latest_reply_at: '2026-09-10T12:01:00Z',
      },
    });
    const extraThread = createMessage('extra-thread', '2026-09-10T12:05:00Z', {
      parent: document,
    });
    testQueryClient.setQueryData<MessageTimelineData>(
      getMessageTimelineQueryKey(document, null),
      {
        pages: [fullPage([cachedRoot])],
        pageParams: [null],
      }
    );
    mocks.get.mockReturnValue(new Promise(() => {}));

    let ran = false;
    const view = render(() =>
      createComponent(QueryClientProvider, {
        client: testQueryClient,
        get children() {
          // 1. loadedThreads contains extra-thread, while cached-root/preview-reply fall back to queryClient's latest timeline.
          const fromExtra = useMessageLink(
            () => document,
            () => 'extra-thread',
            () => [extraThread]
          );
          expect(fromExtra.resolved()).toBe(true);
          expect(fromExtra.rootId()).toBe('extra-thread');
          expect(fromExtra.messageId()).toBe('extra-thread');

          const fallbackToCache = useMessageLink(
            () => document,
            () => 'preview-reply',
            () => [extraThread]
          );
          expect(fallbackToCache.resolved()).toBe(true);
          expect(fallbackToCache.rootId()).toBe('cached-root');
          expect(fallbackToCache.messageId()).toBe('preview-reply');
          expect(fallbackToCache.latestPages()).toHaveLength(1);

          // 2. Once historical-comment-link resolves with deleted_at, fresh item data overrides the stale preview reply.
          testQueryClient.setQueryData<EntityMessage>(
            [
              'historical-comment-link',
              'document',
              document.id,
              'preview-reply',
            ],
            createReply(
              'preview-reply',
              'cached-root',
              '2026-09-10T12:01:00Z',
              {
                deleted_at: '2026-09-10T12:04:00Z',
              }
            )
          );
          const overriddenByFreshItem = useMessageLink(
            () => document,
            () => 'preview-reply'
          );
          expect(overriddenByFreshItem.resolved()).toBe(true);
          expect(overriddenByFreshItem.rootId()).toBe('cached-root');
          expect(overriddenByFreshItem.messageId()).toBe('cached-root');
          ran = true;
          return null;
        },
      })
    );
    view.unmount();
    expect(ran).toBe(true);
  });
});
