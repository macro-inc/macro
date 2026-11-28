import type { EntityData } from '@entity';
import { keyArray } from '@solid-primitives/keyed';
import { type Accessor, createMemo } from 'solid-js';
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

/**
 * Group readers project the parent's combined pages; they never own a second
 * cursor chain, and never map a row: the parent projection already mapped each
 * record to its entity, and the readers only test those against the view.
 */
export function createGraphqlGroupedSoupQueries(
  args: CreateGraphqlGroupedSoupQueriesArgs
) {
  const pendingDeleteKeys = usePendingGraphqlSoupDeleteKeys();
  const byId = createMemo(() => {
    const filter = args.entityFilter();
    const admitted = new Map<string, EntityData>();
    for (const [id, entity] of Object.entries(
      args.initialPage()?.entitiesById ?? {}
    )) {
      if (!filter || filter(entity)) admitted.set(id, entity);
    }
    return admitted;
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
              const entity = byId().get(id);
              return entity ? [entity] : [];
            }),
            pendingDeleteKeys(),
            soupEntityKey
          ),
        })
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
