import { createFakeAttentionFeedClient } from '@queries/attention-feed/tests/fake-client';
import { createComputed, createRoot } from 'solid-js';
import { vi } from 'vitest';
import type {
  InboxFeedSource,
  InboxScope,
} from '../context/notifications-inbox-context';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import {
  createNotificationInboxSource,
  type NotificationInboxSourceOptions,
} from '../queries/notification-inbox-source';
import { inboxEntry, inboxPage } from './wire';

/** The id every clear started in these tests gets. */
export const CLEAR_ID = '0193b1ea-a542-7589-893b-2b4a509c1e76';

const disposals: Array<() => void> = [];
/** Ends every source the test set up; call it from `afterEach`. */
export function disposeSources() {
  for (const dispose of disposals.splice(0)) dispose();
  vi.useRealTimers();
}

/** Let timers at zero and the cache's promise chains run out. */
export const flush = async () => {
  for (let i = 0; i < 5; i++) await vi.advanceTimersByTimeAsync(0);
};

export const WIRE_SCOPE = { rowTypes: [] };

export const docA = inboxEntry({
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
export const docB = inboxEntry({
  docId: 'doc-b',
  sortAt: '2026-02-01T10:05:00Z',
  rows: [
    {
      id: 'document:doc-b#top_level',
      latestAt: '2026-02-01T10:05:00Z',
    },
  ],
});
export const docC = inboxEntry({
  docId: 'doc-c',
  sortAt: '2026-02-01T10:07:00Z',
  rows: [
    {
      id: 'document:doc-c#top_level',
      latestAt: '2026-02-01T10:07:00Z',
    },
  ],
});

export function setup(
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

export async function loaded(mutationData: Record<string, unknown> = {}) {
  const context = setup(mutationData);
  await flush();
  context.fake.queries[0].resolve(inboxPage([docA, docB]));
  await flush();
  return context;
}

/** Every row id the feed lists, as each change lists them. */
export function watchRowIds(feed: InboxFeedSource) {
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
export const wireClear = (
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
export const clearReads = (...answers: unknown[][]) => {
  let read = 0;
  return () => ({
    user: {
      notificationInboxClears: answers[Math.min(read++, answers.length - 1)],
    },
  });
};

export const doneResult = {
  MarkNotificationInboxRowsDone: {
    markNotificationInboxRowsDone: { rowIds: [], undoToken: 'undo-1' },
  },
};
