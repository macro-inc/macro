import type { EntityData } from '@entity';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import { fragmentRecordArbitraries } from '@queries/soup/graphql/soup-record-arbitrary';
import type { GroupSoupQuery } from '@service-storage/graphql/generated/graphql';
import fc from 'fast-check';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => `default ${String(block)}`,
  itemToSafeName: (item: unknown) => `safe ${JSON.stringify(item)}`,
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});
// Spies over the real mappers: every call still maps.
const spies = vi.hoisted(() => ({
  entity: vi.fn(),
  item: vi.fn(),
  itemEntity: vi.fn(),
}));
vi.mock('@queries/soup/graphql/soup-entity', async (importOriginal) => {
  const real =
    await importOriginal<typeof import('@queries/soup/graphql/soup-entity')>();
  spies.entity.mockImplementation(real.graphqlSoupEntity);
  return { ...real, graphqlSoupEntity: spies.entity };
});
vi.mock('@service-storage/graphql-soup', async (importOriginal) => {
  const real =
    await importOriginal<typeof import('@service-storage/graphql-soup')>();
  spies.item.mockImplementation(real.mapGraphqlSoupItem);
  return { ...real, mapGraphqlSoupItem: spies.item };
});
vi.mock('@queries/soup/transform-utils', async (importOriginal) => {
  const real =
    await importOriginal<typeof import('@queries/soup/transform-utils')>();
  spies.itemEntity.mockImplementation(real.mapApiSoupItemToEntity);
  return { ...real, mapApiSoupItemToEntity: spies.itemEntity };
});

import { createGraphqlGroupedSoupProjection } from '@queries/soup/graphql/grouped-projection';
import { createGraphqlGroupedSoupQueries } from '@queries/soup/grouped/graphql/create-graphql-grouped-soup-queries';
import {
  createSoupViewEntityFilter,
  type SoupViewItemFilterSnapshot,
} from './soup-view-item-filter';

type Record =
  GroupSoupQuery['user']['groupSoup']['bins'][number]['items'][number];

/** Rows of every Soup type a grouped page returns, each with a row. */
function records(count: number): Record[] {
  const pools = [...fragmentRecordArbitraries('SoupItemFields').values()].map(
    (records) =>
      fc.sample(records, { numRuns: 200, seed: 12_406 }).filter((record) => {
        try {
          return graphqlSoupEntity(record as never) !== undefined;
        } catch {
          return false;
        }
      })
  );
  const usable = pools.filter((pool) => pool.length > 0);
  return Array.from({ length: count }, (_, index) => {
    const pool = usable[index % usable.length];
    return {
      ...pool[index % pool.length],
      id: `row-${index}`,
    } as Record;
  });
}

function page(rows: Record[]): GroupSoupQuery {
  const bins = new Map<string, Record[]>();
  for (const row of rows)
    bins.set(row.__typename, [...(bins.get(row.__typename) ?? []), row]);
  return {
    user: {
      id: 'viewer',
      groupSoup: {
        bins: [...bins].map(([key, items]) => ({
          key,
          label: key,
          displayOrder: null,
          totalCount: items.length,
          nextCursor: null,
          items,
        })),
      },
    },
  } as GroupSoupQuery;
}

const snapshot: SoupViewItemFilterSnapshot = {
  view: 'home',
  tab: undefined,
  userId: 'viewer',
  tagOptionIds: [],
  tagFilterMode: 'any',
  membership: undefined,
  testPredicates: () => true,
  filterContext: {},
  readFilter: 'all',
  admittedIds: { current: new Set() },
};

describe('a grouped Soup view', () => {
  it('maps each row once, across the list, the view filter and every group', () => {
    createRoot((dispose) => {
      const viewFilter = createSoupViewEntityFilter(snapshot);
      // Reads the name, so a renamed row must be re-tested, and only it.
      const filter = vi.fn(
        (entity: EntityData) => entity.name !== 'hidden' && viewFilter(entity)
      );
      const [source, setSource] = createSignal<GroupSoupQuery>();
      const projected = createGraphqlGroupedSoupProjection(
        source,
        () => ({ type: 'entity_type' }),
        () => ({})
      );
      const readers = createGraphqlGroupedSoupQueries({
        initialPage: () => {
          const data = projected();
          return data?.groups && { ...data, groups: data.groups };
        },
        enabled: () => true,
        entityFilter: () => filter,
      });
      const read = () => {
        let shown = projected()?.entities.length ?? 0;
        for (const reader of readers.list())
          shown += reader.data().entities.length;
        return shown;
      };
      const step = (change: () => void) => {
        spies.entity.mockClear();
        filter.mockClear();
        change();
        const shown = read();
        return {
          shown,
          entities: spies.entity.mock.calls.length,
          filtered: filter.mock.calls.length,
          items: spies.item.mock.calls.length,
          itemEntities: spies.itemEntity.mock.calls.length,
        };
      };
      let rows = records(300);
      spies.item.mockClear();
      spies.itemEntity.mockClear();

      const initial = step(() => setSource(page(rows)));
      expect(initial.entities).toBe(300);
      expect(initial.filtered).toBe(300);
      expect(initial.shown).toBeGreaterThan(300);

      const renamed = rows.findIndex(
        (row) => row.__typename === 'GraphqlSoupChat'
      );
      rows = rows.map((row, index) =>
        index === renamed ? { ...row, chatName: 'changed' } : row
      );
      // The group readers re-test only the patched row.
      const patched = step(() => setSource(page(rows)));
      expect(patched.entities).toBe(1);
      expect(patched.filtered).toBe(1);
      // A result whose rows are all the same objects.
      const unchanged = step(() => setSource(page(rows)));
      expect(unchanged.entities).toBe(0);
      expect(unchanged.filtered).toBe(0);
      rows = rows.map((row) => structuredClone(row));
      const full = step(() => setSource(page(rows)));
      expect(full.entities).toBe(300);
      // Equal rows reconcile into the same entities, so nothing is re-tested.
      expect(full.filtered).toBe(0);
      expect(full.shown).toBe(initial.shown);
      // The REST item is never built on the way.
      expect(full.items).toBe(0);
      expect(full.itemEntities).toBe(0);
      dispose();
    });
  });
});
