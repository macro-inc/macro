import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { describe, expect, it } from 'vitest';
import {
  createDirectRecordChoice,
  materializeReconciledSoup,
  soupItemKey,
  soupReconciliationBaseline,
  unreconciledServerRecords,
} from './reconciliation';

const item = (id: string, typename = 'GraphqlSoupDocument') =>
  ({
    __typename: typename,
    id,
    documentName: id,
    createdAt: '2026-01-01T00:00:00.123456Z',
    updatedAt: '2026-02-01T00:00:00.654321Z',
  }) as GraphqlSoupItem;

describe('flat Soup baseline reconciliation', () => {
  it('uses normalized identities across entity kinds and preserves timestamp precision', () => {
    const document = item('same');
    const project = item('same', 'GraphqlSoupProject');
    const chat = item('same', 'GraphqlSoupChat');
    expect(
      soupReconciliationBaseline(
        [document, project, chat, document],
        'UPDATED_AT'
      )
    ).toEqual(
      [document, project, chat].map((record) => ({
        key: soupItemKey(record),
        sortTimestamp: '2026-02-01T00:00:00.654321Z',
      }))
    );
    expect(
      soupReconciliationBaseline([document], 'CREATED_AT')?.[0].sortTimestamp
    ).toBe('2026-01-01T00:00:00.123456Z');
  });

  it('refuses missing sort evidence and oversized baselines rather than dropping server rows', () => {
    expect(
      soupReconciliationBaseline(
        [{ ...item('a'), updatedAt: undefined } as unknown as GraphqlSoupItem],
        'UPDATED_AT'
      )
    ).toBeUndefined();
    expect(
      soupReconciliationBaseline(
        Array.from({ length: 5001 }, (_, i) => item(String(i))),
        'UPDATED_AT'
      )
    ).toBeUndefined();
  });

  it('merges new server rows without duplicates or resurrecting covered removals', () => {
    const kept = item('kept');
    const removed = item('removed');
    const candidate = item('candidate');
    const nextPage = item('next-page');
    const sameIdProject = item('candidate', 'GraphqlSoupProject');
    const baselineKeys = new Set([soupItemKey(kept), soupItemKey(removed)]);
    const displayedKeys = new Set([soupItemKey(kept), soupItemKey(candidate)]);
    expect(
      unreconciledServerRecords(
        [kept, removed, candidate, nextPage, nextPage, sameIdProject],
        baselineKeys,
        displayedKeys
      )
    ).toEqual([nextPage, sameIdProject]);
    expect(baselineKeys.size).toBe(2);
    expect(displayedKeys.size).toBe(2);
  });

  it('retains unknown baseline display data, omits unrenderable new items and never resurrects removals', () => {
    const kept = item('kept');
    const removed = item('removed');
    const newItem = item('new');
    const selected = [{ recordKey: soupItemKey(newItem), record: newItem }];
    expect(
      materializeReconciledSoup(
        [
          soupItemKey(newItem),
          soupItemKey(kept),
          'GraphqlSoupDocument:unrenderable',
          soupItemKey(kept),
        ],
        selected,
        [kept, removed]
      )
    ).toEqual([newItem, kept]);
  });
});

describe('a direct read meeting the cache', () => {
  const channel = (fields: Record<string, unknown>) =>
    ({
      __typename: 'GraphqlSoupChannel',
      id: 'channel',
      channelName: 'old name',
      unreadNotifications: [],
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00.000001Z',
      ...fields,
    }) as unknown as GraphqlSoupItem;

  it('orders timestamps one microsecond apart', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-01T00:00:00.000002Z',
    });
    expect(choose(channel({}), server)).toBe(server);
  });

  it('keeps the cache copy on a tie or when it is newer', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const cached = channel({ channelName: 'local edit' });
    expect(choose(cached, channel({}))).toBe(cached);
    const newer = channel({ updatedAt: '2026-01-02T00:00:00Z' });
    expect(choose(newer, channel({}))).toBe(newer);
  });

  it('shows an unread edge the cache writes after its first answer', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-02T00:00:00Z',
    });
    expect(choose(channel({}), server)).toBe(server);
    const unread = [{ id: 'notification' }];
    expect(
      choose(channel({ unreadNotifications: unread }), server)
    ).toMatchObject({
      channelName: 'server name',
      unreadNotifications: unread,
    });
  });

  it('shows an unread edge already in the cache first answer', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const unread = [{ id: 'notification' }];
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-02T00:00:00Z',
    });
    expect(
      choose(channel({ unreadNotifications: unread }), server)
    ).toMatchObject({
      channelName: 'server name',
      unreadNotifications: unread,
    });
  });

  it('keeps newer server fields when an older server copy reaches the cache', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-02T00:00:00Z',
    });
    expect(choose(channel({}), server)).toBe(server);
    const unread = [{ id: 'notification' }];
    const lagging = channel({
      channelName: 'intermediate name',
      updatedAt: '2026-01-01T12:00:00Z',
      unreadNotifications: unread,
    });
    expect(choose(lagging, server)).toEqual({
      ...server,
      unreadNotifications: unread,
    });
  });

  it('shows any field the cache changed while the record time stayed put', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      isParticipant: true,
      updatedAt: '2026-01-02T00:00:00Z',
    });
    expect(choose(channel({ isParticipant: true }), server)).toBe(server);
    expect(choose(channel({ isParticipant: false }), server)).toEqual({
      ...server,
      isParticipant: false,
    });
  });

  it('keeps a field the cache wrote after a later write puts back its first value', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      isFavorited: true,
      updatedAt: '2026-01-02T00:00:00Z',
    });
    expect(choose(channel({ isFavorited: false }), server)).toBe(server);
    // Favorited here, then unfavorited: both writes keep the record's time.
    expect(choose(channel({ isFavorited: true }), server)).toBe(server);
    expect(choose(channel({ isFavorited: false }), server)).toEqual({
      ...server,
      isFavorited: false,
    });
  });

  it('shows a copy a pending write shaped and never compares later copies to it', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-02T00:00:00Z',
    });
    const pending = channel({ channelName: 'renaming' });
    expect(choose(pending, server, true)).toBe(pending);
    // The write was refused, and the cache copy is what it was before.
    expect(choose(channel({}), server)).toBe(server);
  });

  it('shows the later of the two views', () => {
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-02T00:00:00Z',
      viewedAt: '2026-01-02T00:00:00Z',
    });
    // Viewed here after the direct read.
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(
        channel({ viewedAt: '2026-01-03T00:00:00Z' }),
        server
      )
    ).toEqual({ ...server, viewedAt: '2026-01-03T00:00:00Z' });
    // Viewed on another device, which the server copy carries.
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(
        channel({ viewedAt: '2026-01-01T00:00:00Z' }),
        server
      )
    ).toBe(server);
    // Never viewed by the server copy's account.
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(
        channel({ viewedAt: '2026-01-01T00:00:00Z' }),
        channel({ ...server, viewedAt: null })
      )
    ).toMatchObject({ viewedAt: '2026-01-01T00:00:00Z' });
  });

  it('shows the later view on a copy the cache keeps', () => {
    const viewedElsewhere = channel({ viewedAt: '2026-01-03T00:00:00Z' });
    // A local edit the server copy lacks wins the tie.
    const edited = channel({
      channelName: 'local edit',
      viewedAt: '2026-01-01T00:00:00Z',
    });
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(edited, viewedElsewhere)
    ).toEqual({ ...edited, viewedAt: '2026-01-03T00:00:00Z' });
    // So does a copy a pending write shaped.
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(edited, viewedElsewhere, true)
    ).toEqual({ ...edited, viewedAt: '2026-01-03T00:00:00Z' });
    // A view written here after the server's stays.
    const viewedHere = channel({ viewedAt: '2026-01-04T00:00:00Z' });
    expect(
      createDirectRecordChoice<GraphqlSoupItem>()(viewedHere, viewedElsewhere)
    ).toBe(viewedHere);
  });

  it('starts over from a cache copy older than its first answer', () => {
    const choose = createDirectRecordChoice<GraphqlSoupItem>();
    const server = channel({
      channelName: 'server name',
      updatedAt: '2026-01-03T00:00:00Z',
    });
    choose(channel({ updatedAt: '2026-01-02T00:00:00Z' }), server);
    const older = channel({ channelName: 'older name' });
    expect(choose(older, server)).toBe(server);
  });
});
