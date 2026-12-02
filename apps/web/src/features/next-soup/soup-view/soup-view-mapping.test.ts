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
// A spy over the real mapper: every call still maps.
const spies = vi.hoisted(() => ({ entity: vi.fn() }));
vi.mock('@queries/soup/graphql/soup-entity', async (importOriginal) => {
  const real =
    await importOriginal<typeof import('@queries/soup/graphql/soup-entity')>();
  spies.entity.mockImplementation(real.graphqlSoupEntity);
  return { ...real, graphqlSoupEntity: spies.entity };
});

import { createGraphqlGroupedSoupProjection } from '@queries/soup/graphql/grouped-projection';
import { createGraphqlGroupedSoupQueries } from '@queries/soup/grouped/graphql/create-graphql-grouped-soup-queries';
import {
  createSoupViewEntityFilter,
  type SoupViewFilterSnapshot,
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

const snapshot: SoupViewFilterSnapshot = {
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
  it.each([1_000, 2_000])(
    'maps each row once, across the list, the view filter and every group, at %i rows',
    (count) => {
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
          };
        };
        let rows = records(count);

        const initial = step(() => setSource(page(rows)));
        expect(initial.entities).toBe(count);
        expect(initial.filtered).toBe(count);
        expect(initial.shown).toBeGreaterThan(count);

        const renamed = rows.findIndex(
          (row) => row.__typename === 'GraphqlSoupChat'
        );
        rows = rows.map((row, index) =>
          index === renamed ? { ...row, chatName: 'changed' } : row
        );
        // One push that changes one row maps and re-tests only that row.
        const patched = step(() => setSource(page(rows)));
        expect(patched.entities).toBe(1);
        expect(patched.filtered).toBe(1);
        // A result whose rows are all the same objects.
        const unchanged = step(() => setSource(page(rows)));
        expect(unchanged.entities).toBe(0);
        expect(unchanged.filtered).toBe(0);
        rows = rows.map((row) => structuredClone(row));
        const full = step(() => setSource(page(rows)));
        expect(full.entities).toBe(count);
        // Equal rows reconcile into the same entities, so nothing is re-tested.
        expect(full.filtered).toBe(0);
        expect(full.shown).toBe(initial.shown);
        dispose();
      });
    }
  );
});
