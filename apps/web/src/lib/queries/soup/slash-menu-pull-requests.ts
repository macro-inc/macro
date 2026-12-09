import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { isGithubPrEntity } from '@entity';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo } from 'solid-js';
import { queryReadyGate } from '../gate';
import { useSoupItemsQuery } from './items';

/** GitHub pull requests only, recently opened first. */
export const SLASH_MENU_PULL_REQUESTS_INPUT: SoupInitialInput =
  soupInputFromQuery(
    defineQueryFilters({
      include: { foreignEntitySource: ['github_pull_request'] },
    }),
    { limit: 500, sort: { method: 'VIEWED_UPDATED' } }
  ).initial;

/** Accessible pull requests, using the same live feed as the PR list. */
export function useSlashMenuPullRequests(enabled: Accessor<boolean>) {
  const query = useSoupItemsQuery(
    () => SLASH_MENU_PULL_REQUESTS_INPUT,
    () => ({
      enabled: enabled(),
      showSupportedForeignEntities: true,
      ignoresNotifications: true,
      staleTime: 60_000,
    })
  );
  const pullRequests = createMemo(() =>
    queryReadyGate(query) ? query.data.entities.filter(isGithubPrEntity) : []
  );
  return { query, pullRequests };
}
