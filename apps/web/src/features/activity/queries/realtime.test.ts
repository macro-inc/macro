import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { ActivityEventFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { revalidateActivityQueries } from '../../../lib/queries/activity/push-registry';
import { createMockGraphql } from '../tests/mock-graphql';
import { feedPage, overviewPage } from '../tests/wire';
import { ACTIVITY_FEED_PAGE_LIMIT, createMyActivityQuery } from './feed-query';
import { createdEvent, recordMergedEvent } from './fixtures';
import {
  createMyActivityOverviewQuery,
  OVERVIEW_PUSH_THROTTLE_MS,
} from './overview-query';

const disposals: Array<() => void> = [];
afterEach(() => {
  for (const dispose of disposals.splice(0)) dispose();
});
const settle = async () => {
  for (let i = 0; i < 8; i++) await Promise.resolve();
};
const row = (id: string) => ({ ...createdEvent, id });
const VIEWER = createdEvent.subjectId;
const OTHER = 'macro|other@example.com';
/** A pushed event, by the viewer unless `subject` says otherwise. */
const pushed = (
  id: string,
  subject = VIEWER,
  occurredAt = '2026-08-22T12:00:00.000Z'
): ActivityEventFieldsFragment => ({
  ...createdEvent,
  id,
  actorId: subject,
  subjectId: subject,
  occurredAt,
});
const reads = (graphql: ReturnType<typeof createMockGraphql>, name: string) =>
  graphql.pending.filter((op) => op.name === name).length;

describe('mounted activity realtime queries', () => {
  it('rebuilds loaded cursor pages without losing the shifted boundary row and refreshes overview', async () => {
    const graphql = createMockGraphql();
    const context = {
      graphql: () => graphql.client,
      currentUserId: () => VIEWER,
    };
    const queries = createRoot((dispose) => {
      disposals.push(dispose);
      return {
        feed: createMyActivityQuery(context, {
          scope: 'mine',
          enabled: () => true,
        }),
        overview: createMyActivityOverviewQuery(context, {
          enabled: () => true,
        }),
      };
    });
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('100'), row('99')], '99'));
    graphql.latest('MyActivityOverview').resolve(overviewPage());
    const more = queries.feed.fetchNextPage();
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('98'), row('97')], '97'));
    await more;
    const refresh = revalidateActivityQueries(graphql.client, null);
    expect(graphql.latest('MyActivity').variables).toEqual({
      input: { limit: 50, cursor: null },
    });
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('101'), row('100')], '100'));
    graphql.latest('MyActivityOverview').resolve(overviewPage());
    await settle();
    expect(graphql.latest('MyActivity').variables).toEqual({
      input: { limit: 50, cursor: '100' },
    });
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('99'), row('98')], '98'));
    await refresh;
    expect(queries.feed.data?.map((event) => event.id)).toEqual([
      '101',
      '100',
      '99',
      '98',
    ]);
    expect(
      graphql.pending.filter((op) => op.name === 'MyActivityOverview')
    ).toHaveLength(2);
  });
  it('binds query and registration to the same reactive client and removes the registration on disposal', async () => {
    const first = createMockGraphql(),
      second = createMockGraphql();
    const [client, setClient] = createSignal(first.client);
    let dispose!: () => void;
    createRoot((cleanup) => {
      dispose = cleanup;
      createMyActivityQuery(
        { graphql: client, currentUserId: () => VIEWER },
        { scope: 'mine', enabled: () => true }
      );
    });
    disposals.push(dispose);
    first.latest('MyActivity').resolve(feedPage([]));
    setClient(() => second.client);
    second.latest('MyActivity').resolve(feedPage([]));
    const firstCount = first.pending.length;
    await revalidateActivityQueries(first.client, null);
    expect(first.pending).toHaveLength(firstCount);
    const pending = revalidateActivityQueries(second.client, null);
    expect(second.pending).toHaveLength(2);
    second.latest('MyActivity').resolve(feedPage([]));
    await pending;
    dispose();
    await revalidateActivityQueries(second.client, null);
    expect(second.pending).toHaveLength(2);
  });
});

describe('activity pushes', () => {
  function mountFeed(scope: 'mine' | 'team') {
    const graphql = createMockGraphql();
    const feed = createRoot((dispose) => {
      disposals.push(dispose);
      return createMyActivityQuery(
        { graphql: () => graphql.client, currentUserId: () => VIEWER },
        { scope, enabled: () => true }
      );
    });
    graphql.latest('MyActivity').resolve(feedPage([row('100'), row('99')]));
    return { graphql, feed };
  }

  it("shows the viewer's own pushed events on top of their feed without a read", async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
      pushed('102', VIEWER, '2026-08-23T12:00:00.000Z'),
      pushed('other', OTHER),
      {
        ...pushed('appearance'),
        action: {
          __typename: 'GraphqlActivityUnknownAction',
          tag: 'appearance_changed',
          payload: null,
        },
      },
    ]);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(1);
    expect(feed.data?.map((event) => event.id)).toEqual([
      '102',
      '101',
      '100',
      '99',
    ]);
  });

  it('reads the feed again once a page of pushed events waits on top, and takes them in', async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    const ids = Array.from({ length: ACTIVITY_FEED_PAGE_LIMIT }, (_, index) =>
      String(200 + index)
    );
    const almost = ids.slice(0, -1).map((id) => pushed(id));
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), almost);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(1);

    const full = revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed(ids.at(-1) ?? ''),
    ]);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(2);
    graphql.latest('MyActivity').resolve(feedPage([...ids].reverse().map(row)));
    await full;
    expect(feed.data).toHaveLength(ACTIVITY_FEED_PAGE_LIMIT);
  });

  it('takes no pushed events while the feed is not reading', async () => {
    const graphql = createMockGraphql();
    const [enabled, setEnabled] = createSignal(true);
    const feed = createRoot((dispose) => {
      disposals.push(dispose);
      return createMyActivityQuery(
        { graphql: () => graphql.client, currentUserId: () => VIEWER },
        { scope: 'mine', enabled }
      );
    });
    graphql.latest('MyActivity').resolve(feedPage([row('100')]));
    await settle();
    setEnabled(false);
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
    ]);
    await settle();
    expect(feed.data?.map((event) => event.id)).toEqual(['100']);
  });

  it('reads nothing for activity that is not in the feed', async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('other', OTHER),
    ]);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(1);
    expect(feed.data?.map((event) => event.id)).toEqual(['100', '99']);
  });

  it('reads the feed again for a change that names no events, such as lost access', async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    const refresh = revalidateActivityQueries(
      graphql.client,
      new Set(['doc-1'])
    );
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(2);
    graphql.latest('MyActivity').resolve(feedPage([row('99')]));
    await refresh;
    expect(feed.data?.map((event) => event.id)).toEqual(['99']);
  });

  it('keeps pushed events on top when the read after them fails', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      const { graphql, feed } = mountFeed('mine');
      await settle();
      await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
        pushed('101'),
      ]);
      const reconnect = revalidateActivityQueries(graphql.client, null);
      await settle();
      graphql.latest('MyActivity').fail('unavailable');
      await reconnect;
      expect(feed.data?.map((event) => event.id)).toEqual(['101', '100', '99']);
    } finally {
      warn.mockRestore();
    }
  });

  it('starts a second read after one in flight, so an event pushed between them stays', async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    const first = revalidateActivityQueries(graphql.client, null);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(2);
    const early = graphql.latest('MyActivity');
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
    ]);
    const second = revalidateActivityQueries(graphql.client, null);
    const third = revalidateActivityQueries(graphql.client, null);
    await settle();
    // The read from before the push answers without it; the event stays.
    early.resolve(feedPage([row('100'), row('99')]));
    await first;
    await settle();
    expect(feed.data?.map((event) => event.id)).toEqual(['101', '100', '99']);
    // One more read, shared by both later asks, starts after the first.
    expect(reads(graphql, 'MyActivity')).toBe(3);
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('101'), row('100'), row('99')]));
    await Promise.all([second, third]);
    expect(feed.data?.map((event) => event.id)).toEqual(['101', '100', '99']);
  });

  it('keeps a pushed event once, after a full read includes it', async () => {
    const { graphql, feed } = mountFeed('mine');
    await settle();
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
    ]);
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
    ]);
    const reconnect = revalidateActivityQueries(graphql.client, null);
    graphql
      .latest('MyActivity')
      .resolve(feedPage([row('101'), row('100'), row('99')]));
    await reconnect;
    expect(feed.data?.map((event) => event.id)).toEqual(['101', '100', '99']);
  });

  it("reads the team feed again only for someone else's activity", async () => {
    const { graphql } = mountFeed('team');
    await settle();
    await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
      pushed('101'),
    ]);
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(1);

    const refresh = revalidateActivityQueries(
      graphql.client,
      new Set(['doc-1']),
      [pushed('102', OTHER)]
    );
    await settle();
    expect(reads(graphql, 'MyActivity')).toBe(2);
    graphql.latest('MyActivity').resolve(feedPage([row('102')]));
    await refresh;
  });

  it("reads the overview again once per run of the viewer's own pushes", async () => {
    vi.useFakeTimers();
    try {
      const graphql = createMockGraphql();
      createRoot((dispose) => {
        disposals.push(dispose);
        createMyActivityOverviewQuery(
          { graphql: () => graphql.client, currentUserId: () => VIEWER },
          { enabled: () => true }
        );
      });
      graphql.latest('MyActivityOverview').resolve(overviewPage());
      await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
        pushed('other', OTHER),
      ]);
      await vi.advanceTimersByTimeAsync(OVERVIEW_PUSH_THROTTLE_MS);
      expect(reads(graphql, 'MyActivityOverview')).toBe(1);

      for (const id of ['1', '2', '3'])
        await revalidateActivityQueries(graphql.client, new Set(['doc-1']), [
          pushed(id),
        ]);
      expect(reads(graphql, 'MyActivityOverview')).toBe(1);
      await vi.advanceTimersByTimeAsync(OVERVIEW_PUSH_THROTTLE_MS);
      expect(reads(graphql, 'MyActivityOverview')).toBe(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it('reads the overview again at once for a change that names no events', async () => {
    const graphql = createMockGraphql();
    createRoot((dispose) => {
      disposals.push(dispose);
      createMyActivityOverviewQuery(
        { graphql: () => graphql.client, currentUserId: () => VIEWER },
        { enabled: () => true }
      );
    });
    graphql.latest('MyActivityOverview').resolve(overviewPage());
    const refresh = revalidateActivityQueries(
      graphql.client,
      new Set(['doc-1'])
    );
    expect(reads(graphql, 'MyActivityOverview')).toBe(2);
    graphql.latest('MyActivityOverview').resolve(overviewPage());
    await refresh;
  });
});

for (const scope of ['mine', 'team'] as const) {
  it(`drops loaded ${scope} CRM activity and pushed merge names on a denial in the same tab`, async () => {
    const graphql = createMockGraphql();
    const feed = createRoot((dispose) => {
      disposals.push(dispose);
      return createMyActivityQuery(
        { graphql: () => graphql.client, currentUserId: () => VIEWER },
        { scope, enabled: () => true }
      );
    });
    graphql.latest('MyActivity').resolve(feedPage([recordMergedEvent]));
    expect(feed.data?.map((event) => event.id)).toEqual(['evt-merge']);
    if (scope === 'mine') {
      await revalidateActivityQueries(
        graphql.client,
        new Set(),
        [{ ...recordMergedEvent, id: 'pushed-merge' }]
      );
      expect(feed.data?.map((event) => event.id)).toContain('pushed-merge');
    }
    await cacheSessionGeneration.transition(async () => {});
    expect(feed.data).toBeUndefined();
    graphql.latest('MyActivity').resolve(feedPage([]));
    expect(feed.data).toEqual([]);
  });
}
