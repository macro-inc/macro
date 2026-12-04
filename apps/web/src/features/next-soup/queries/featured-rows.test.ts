import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

const soup = vi.hoisted(() => ({
  input: undefined as (() => { limit?: number | null }) | undefined,
  options: undefined as
    | (() => { enabled?: boolean; graphqlCacheFirstEntities?: unknown })
    | undefined,
  query: { isPending: false, data: { entities: [] as unknown[] } },
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (
    input: typeof soup.input,
    options: typeof soup.options
  ) => {
    soup.input = input;
    soup.options = options;
    return soup.query;
  },
}));

import type { EntityData } from '@entity';
import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import {
  type FeaturedRowRef,
  featuredRowReads,
  featuredRowsSoupInput,
  useFeaturedRows,
} from './featured-rows';

afterEach(() => vi.useRealTimers());

it('reads the featured documents once typing settles, cache first', () => {
  vi.useFakeTimers();
  const [ids, setIds] = createSignal<FeaturedRowRef[]>([]);
  const { documents, dispose } = createRoot((dispose) => ({
    dispose,
    documents: useFeaturedRows(ids),
  }));
  expect(soup.options?.().enabled).toBe(false);
  expect(documents()).toEqual([]);

  soup.query.data = { entities: [{ id: 'task-1' }] };
  setIds([
    { type: 'document', id: 'task-2' },
    { type: 'document', id: 'task-1' },
    { type: 'document', id: 'task-1' },
  ]);
  vi.advanceTimersByTime(100);
  expect(soup.options?.().enabled).toBe(false);
  expect(documents()).toEqual([]);

  vi.advanceTimersByTime(50);
  expect(soup.options?.()).toMatchObject({
    enabled: true,
    graphqlCacheFirstEntities: [
      { entityType: 'DOCUMENT', entityId: 'task-1' },
      { entityType: 'DOCUMENT', entityId: 'task-2' },
    ],
  });
  expect(soup.input?.().limit).toBe(2);
  expect(documents()).toEqual([{ id: 'task-1' }]);
  dispose();
});

it.each([1, 25, 50])(
  'sends the first page and input key %i featured documents sent before',
  (n) => {
    expect(
      firstPageRecord(
        featuredRowsSoupInput(
          recordedIds('10', n).map((id) => ({ type: 'document', id }))
        )
      )
    ).toEqual(recordedFirstPage(`featured.${n}`));
  }
);

it('reads featured channels, chats and folders too, cache first', () => {
  vi.useFakeTimers();
  const [refs, setRefs] = createSignal<FeaturedRowRef[]>([]);
  const { dispose } = createRoot((dispose) => ({
    dispose,
    rows: useFeaturedRows(refs),
  }));
  setRefs([
    { type: 'channel', id: 'channel-1' },
    { type: 'chat', id: 'chat-1' },
    { type: 'project', id: 'folder-1' },
    { type: 'document', id: 'doc-1' },
  ]);
  vi.advanceTimersByTime(150);
  expect(soup.options?.().graphqlCacheFirstEntities).toEqual([
    { entityType: 'CHANNEL', entityId: 'channel-1' },
    { entityType: 'CHAT', entityId: 'chat-1' },
    { entityType: 'DOCUMENT', entityId: 'doc-1' },
    { entityType: 'PROJECT', entityId: 'folder-1' },
  ]);
  expect(soup.input?.().limit).toBe(4);
  dispose();
});

it('names each featured row by its own id, and a folder as itself', () => {
  const { filters, limit } = featuredRowsSoupInput([
    { type: 'channel', id: 'channel-1' },
    { type: 'chat', id: 'chat-1' },
    { type: 'project', id: 'folder-1' },
    { type: 'document', id: 'doc-1' },
  ]);
  expect(limit).toBe(4);
  expect(filters).toMatchObject({
    channelFilter: { literal: { channelId: 'channel-1' } },
    chatFilter: { literal: { chatId: 'chat-1' } },
    projectFilter: { literal: { projectIdSelf: 'folder-1' } },
    documentFilter: { literal: { id: 'doc-1' } },
  });
});

const listedLocal = [
  { id: 'channel-1', type: 'channel', name: 'budget one' },
  { id: 'channel-2', type: 'channel', name: 'budget two' },
  { id: 'channel-3', type: 'channel', name: 'budget three' },
  { id: 'channel-4', type: 'channel', name: 'budget four' },
  { id: 'channel-5', type: 'channel', name: 'budget five' },
  { id: 'thread-1', type: 'email', name: 'budget' },
  { id: 'folder-1', type: 'project', name: 'budget files' },
  { id: 'task-1', type: 'document', name: 'budget review' },
] as unknown as EntityData[];

it('on Search, reads the chats it folds apart, and only once they are listed', () => {
  const listed = [
    { type: 'channel', id: 'channel-1' },
    { type: 'channel', id: 'channel-2' },
    { type: 'project', id: 'folder-1' },
    { type: 'document', id: 'task-1' },
  ];
  const folded = ['3', '4', '5'].map((n) => ({
    type: 'channel',
    id: `channel-${n}`,
  }));
  expect(
    featuredRowReads(listedLocal, {
      searchView: true,
      text: 'budget',
      chatsFolded: true,
    })
  ).toEqual({ listed, unfolded: [] });
  expect(
    featuredRowReads(listedLocal, {
      searchView: true,
      text: 'budget',
      chatsFolded: false,
    })
  ).toEqual({ listed, unfolded: folded });
});

it('in other lists, reads the featured documents only', () => {
  expect(
    featuredRowReads(listedLocal, {
      searchView: false,
      text: 'budget',
      chatsFolded: true,
    })
  ).toEqual({ listed: [{ type: 'document', id: 'task-1' }], unfolded: [] });
});
