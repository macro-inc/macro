import type { EntityData } from '@entity';
import { keyArray } from '@solid-primitives/keyed';
import { type Accessor, createMemo } from 'solid-js';
import { arrayEquals } from '../../../../core/util/compareUtils';
import type { GroupedSoupPaging } from '../../graphql/create-grouped-soup-live-query';
import { soupEntityKey } from '../../graphql/entity-input';
import {
  usePendingGraphqlSoupDeleteKeys,
  withoutPendingSoupEntities,
} from '../../graphql/optimistic-deletions';
import type { SoupAstItemsData, SoupEntityFilter } from '../../items';
import type { GroupMeta } from '../types';

export type GroupQueryData = { entities: EntityData[] };

type GraphqlGroupedInitialPage = {
  cachedMail?: boolean;
  entitiesById?: SoupAstItemsData['entitiesById'];
  groups: GroupMeta[];
};

type CreateGraphqlGroupedSoupQueriesArgs = {
  initialPage: Accessor<GraphqlGroupedInitialPage | undefined>;
  groupedPaging?: Accessor<GroupedSoupPaging | undefined>;
  enabled: Accessor<boolean>;
  entityFilter: Accessor<SoupEntityFilter | undefined>;
};

const NO_ENTITIES: Record<string, EntityData> = {};

/**
 * Group readers project the parent's combined pages; they never own a second
 * cursor chain, and never map a row: the parent projection already mapped each
 * record to its entity, and the readers only test those against the view.
 */
export function createGraphqlGroupedSoupQueries(
  args: CreateGraphqlGroupedSoupQueriesArgs
) {
  const pendingDeleteKeys = usePendingGraphqlSoupDeleteKeys();
  const entitiesById = createMemo(
    () => args.initialPage()?.entitiesById ?? NO_ENTITIES
  );
  const ids = createMemo(() => Object.keys(entitiesById()), undefined, {
    equals: arrayEquals,
  });
  const filter = createMemo(() => args.entityFilter());
  // One admission per row. Entities are keyed stores, so a patched row
  // re-tests only that row, and a new result re-tests only the rows it
  // replaced; a filter change re-tests every row.
  const admissions = keyArray(
    ids,
    (id) => id,
    (id) => {
      const entity = createMemo(() => entitiesById()[id()]);
      return createMemo(() => {
        const row = entity();
        const test = filter();
        return row && (!test || test(row)) ? row : undefined;
      });
    }
  );
  const admitted = createMemo(() => {
    const rows = admissions();
    return new Map(ids().map((id, index) => [id, rows[index]]));
  });
  const paging = () =>
    args.initialPage()?.cachedMail ? undefined : args.groupedPaging?.();
  const list = keyArray(
    () => args.initialPage()?.groups ?? [],
    (group) => group.key,
    (group) => ({
      key: group().key,
      data: createMemo(
        (): GroupQueryData => ({
          entities: withoutPendingSoupEntities(
            group().itemIds.flatMap((id) => {
              const entity = admitted().get(id)?.();
              return entity ? [entity] : [];
            }),
            pendingDeleteKeys(),
            soupEntityKey
          ),
        }),
        undefined,
        {
          equals: (previous, next) =>
            arrayEquals(previous.entities, next.entities),
        }
      ),
      hasNextPage: () => paging()?.hasNextPage(group().key) ?? false,
      isFetchingNextPage: () =>
        paging()?.isFetchingNextPage(group().key) ?? false,
      error: () => paging()?.error(group().key) ?? null,
      fetchNextPage: async () => {
        if (args.enabled()) await paging()?.fetchNextPage(group().key);
      },
      resetToInitialPage: () => paging()?.resetToInitialPage(),
    })
  );
  return {
    list,
    map: createMemo(() => new Map(list().map((query) => [query.key, query]))),
    resetToInitialPage: () => paging()?.resetToInitialPage(),
  };
}
