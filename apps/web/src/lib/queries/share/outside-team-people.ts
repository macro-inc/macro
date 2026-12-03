import { throwOnErr } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryReadyGate } from '../gate';
import { sharePermissionKeys } from './keys';

/** A task (a document) or a project (an initiative) the viewer can edit. */
export type OutsideTeamEntity = {
  entityType: 'document' | 'initiative';
  id: string;
};

// Revalidated each time a picker opens after a grant made elsewhere.
const OUTSIDE_TEAM_PEOPLE_STALE_TIME = 15_000;

export function outsideTeamPeopleQueryOptions(
  entity: OutsideTeamEntity | undefined
) {
  return queryOptions({
    queryKey: sharePermissionKeys.outsideTeamPeople(
      entity?.entityType ?? '',
      entity?.id ?? ''
    ).queryKey,
    queryFn: async () => {
      if (!entity) return [];
      const response = await throwOnErr(() =>
        storageServiceClient.getOutsideTeamPeople({
          entityType: entity.entityType,
          entityId: entity.id,
        })
      );
      return response.user_ids;
    },
    enabled: !!entity,
    staleTime: OUTSIDE_TEAM_PEOPLE_STALE_TIME,
  });
}

/**
 * The people outside the viewer's team who can already open `entity`.
 */
export function useOutsideTeamPeople(
  entity: Accessor<OutsideTeamEntity | undefined>
) {
  const query = useQuery(() => outsideTeamPeopleQueryOptions(entity()));
  return {
    /**
     * Their ids, those it is shared with by name first; `undefined` until the
     * lookup answers, and while it fails or has no entity.
     */
    ids: (): string[] | undefined =>
      queryReadyGate(query) ? query.data : undefined,
    /**
     * Whether `ids` is fresh or was read since this mount, not an older answer
     * that a refetch, after a grant made elsewhere, is about to replace or
     * failed to.
     */
    current: () =>
      query.isSuccess && (!query.isStale || query.isFetchedAfterMount),
  };
}
