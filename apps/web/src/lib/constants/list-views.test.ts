import type { EntityData } from '@entity';
import {
  clearOwnTouchFloors,
  ownTouchStamp,
} from '@queries/soup/normalized-cache/own-touch';
import { afterEach, describe, expect, it } from 'vitest';
import { entityMatchesListView } from './list-views';

const documentItem = (touchedAt?: string): EntityData =>
  ({
    type: 'document',
    id: 'd-1',
    name: 'doc',
    ownerId: 'owner',
    ...(touchedAt ? { touchedAt } : {}),
  }) as EntityData;

afterEach(() => {
  clearOwnTouchFloors();
});

describe('entityMatchesListView', () => {
  it('recent admits only rows carrying a touch timestamp', () => {
    // Membership in the recent view is "did I touch it": a websocket insert
    // of someone else's entity (no touch stamp) must not enter the feed.
    expect(entityMatchesListView(documentItem(), 'recent')).toBe(false);
    expect(
      entityMatchesListView(documentItem('2026-08-15T00:00:00Z'), 'recent')
    ).toBe(true);
  });

  it('recent admits rows with an outstanding optimistic own-touch', () => {
    // Own creations arrive via a single-entity fetch that carries no
    // touch stamp; the recorded floor is what admits them.
    ownTouchStamp('d-1');
    expect(entityMatchesListView(documentItem(), 'recent')).toBe(true);
  });

  it('inbox admits rows regardless of touch', () => {
    expect(entityMatchesListView(documentItem(), 'home')).toBe(true);
  });
});
