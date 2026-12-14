import type { UserUnsubscribe } from '@service-notification/generated/schemas/userUnsubscribe';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  indexMutePreferences,
  isMentionsOnlyItem,
  isMutedItem,
  mentionsOnlyItemIds,
} from './notification';

const CHANNEL = { item_id: 'channel-one', item_type: 'channel' };

/** The list scan the index replaces: the first live entry for the item. */
function scannedPreference(
  preferences: readonly UserUnsubscribe[],
  item: UserUnsubscribe
): UserUnsubscribe | undefined {
  const normalize = (type: string) =>
    type === 'email'
      ? 'email_thread'
      : type === 'foreign'
        ? 'foreign_entity'
        : type;
  return preferences.find(
    (entry) =>
      entry.item_id === item.item_id &&
      normalize(entry.item_type) === normalize(item.item_type) &&
      (!entry.snoozed_until || Date.parse(entry.snoozed_until) > Date.now())
  );
}

afterEach(() => {
  vi.useRealTimers();
});

describe('item notification preferences', () => {
  it('treats a mentions-only channel as notifying, not muted', () => {
    const preferences = indexMutePreferences([
      { ...CHANNEL, mentions_only: true },
    ]);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(true);
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
  });

  it('treats a mute as muted, not mentions only', () => {
    const preferences = indexMutePreferences([
      { ...CHANNEL, snoozed_until: null },
    ]);
    expect(isMutedItem(preferences, CHANNEL)).toBe(true);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(false);
  });

  it('reports neither for other channels or an expired snooze', () => {
    const preferences = indexMutePreferences([
      { ...CHANNEL, snoozed_until: '2000-01-01T00:00:00Z' },
      { item_id: 'channel-two', item_type: 'channel', mentions_only: true },
    ]);
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(false);
  });

  it('uses the first live entry after expired ones', () => {
    const preferences = indexMutePreferences([
      { ...CHANNEL, snoozed_until: '2000-01-01T00:00:00Z' },
      { ...CHANNEL, mentions_only: true },
      { ...CHANNEL, snoozed_until: null },
    ]);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(true);
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
  });

  it('matches row types to the stored mute types', () => {
    const preferences = indexMutePreferences([
      { item_id: 'thread', item_type: 'email_thread' },
      { item_id: 'pull', item_type: 'foreign', mentions_only: true },
    ]);
    expect(
      isMutedItem(preferences, { item_id: 'thread', item_type: 'email' })
    ).toBe(true);
    expect(
      isMentionsOnlyItem(preferences, {
        item_id: 'pull',
        item_type: 'foreign_entity',
      })
    ).toBe(true);
    expect(
      isMutedItem(preferences, { item_id: 'thread', item_type: 'document' })
    ).toBe(false);
  });

  it('ends a snooze that expires after the index was built', () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2030-01-01T00:00:00Z'));
    const preferences = indexMutePreferences([
      { ...CHANNEL, snoozed_until: '2030-01-01T01:00:00Z' },
    ]);
    expect(isMutedItem(preferences, CHANNEL)).toBe(true);

    vi.setSystemTime(new Date('2030-01-01T02:00:00Z'));
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
  });

  it('agrees with a scan of the list on mixed input', () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2030-01-01T00:00:00Z'));
    const preferences: UserUnsubscribe[] = [
      { item_id: 'a', item_type: 'channel', mentions_only: true },
      { item_id: 'a', item_type: 'channel', snoozed_until: null },
      {
        item_id: 'b',
        item_type: 'channel',
        snoozed_until: '2029-12-31T00:00:00Z',
      },
      { item_id: 'b', item_type: 'channel', mentions_only: true },
      {
        item_id: 'c',
        item_type: 'channel',
        snoozed_until: '2030-06-01T00:00:00Z',
      },
      { item_id: 'a', item_type: 'document' },
      { item_id: 'e', item_type: 'email', mentions_only: true },
      { item_id: 'e', item_type: 'email_thread' },
      { item_id: 'f', item_type: 'foreign_entity', mentions_only: false },
      { item_id: 'd', item_type: 'channel', mentions_only: false },
    ];
    const items: UserUnsubscribe[] = [
      'channel',
      'document',
      'email',
      'email_thread',
      'foreign',
      'foreign_entity',
      'chat',
    ].flatMap((item_type) =>
      ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map((item_id) => ({
        item_id,
        item_type,
      }))
    );
    const index = indexMutePreferences(preferences);

    for (const item of items) {
      const scanned = scannedPreference(preferences, item);
      expect(isMutedItem(index, item)).toBe(
        scanned !== undefined && !scanned.mentions_only
      );
      expect(isMentionsOnlyItem(index, item)).toBe(
        scanned?.mentions_only === true
      );
    }
    expect(mentionsOnlyItemIds(index, 'channel')).toEqual(
      new Set(
        preferences
          .filter(
            (item) =>
              item.item_type === 'channel' &&
              scannedPreference(preferences, item)?.mentions_only === true
          )
          .map((item) => item.item_id)
      )
    );
    expect(mentionsOnlyItemIds(index, 'channel')).toEqual(new Set(['a', 'b']));
  });

  it('reads store-backed query data', () => {
    const [store] = createStore({
      data: [{ ...CHANNEL, mentions_only: true }] as UserUnsubscribe[],
    });
    const preferences = indexMutePreferences(store.data);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(true);
    expect(mentionsOnlyItemIds(preferences, 'channel')).toEqual(
      new Set(['channel-one'])
    );
  });

  it('answers every check over thousands of stored entries quickly', () => {
    const types = ['channel', 'email_thread', 'document', 'chat'];
    const [store] = createStore({
      data: Array.from(
        { length: 5000 },
        (_, index): UserUnsubscribe => ({
          item_id: `item-${index}`,
          item_type: types[index % types.length] ?? 'channel',
          mentions_only: index % 3 === 0,
          snoozed_until: index % 5 === 0 ? '2099-01-01T00:00:00Z' : null,
        })
      ),
    });

    const start = performance.now();
    const preferences = indexMutePreferences(store.data);
    const mentionsOnly = mentionsOnlyItemIds(preferences, 'channel');
    let muted = 0;
    for (const item of store.data) {
      if (isMutedItem(preferences, item)) muted += 1;
    }
    const elapsed = performance.now() - start;

    expect(mentionsOnly.size).toBe(417);
    expect(muted).toBe(3333);
    // Scanning the list per entry took about a second here.
    expect(elapsed).toBeLessThan(250);
  });
});
