import type { ShareItemType } from '@core/component/TopBar/linkShare';
import {
  AccessInheritanceDocument,
  type AccessInheritanceQuery,
  type EntityRefInput,
  SetEntityAccessInheritanceDocument,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupNetworkClient } from '@service-storage/graphql-soup';

export type AccessInheritanceState =
  AccessInheritanceQuery['user']['accessInheritance'];

const SHARE_ITEM_TO_ENTITY_TYPE: Partial<
  Record<ShareItemType, EntityRefInput['type']>
> = {
  document: 'DOCUMENT',
  project: 'PROJECT',
  database: 'DATABASE',
  form: 'FORM',
  chat: 'CHAT',
  email: 'EMAIL_THREAD',
  initiative: 'INITIATIVE',
};

/** Maps a Share modal item type to a GraphQL `EntityRefInput` when inheritance applies. */
export function shareItemTypeToAccessInheritanceRef(
  itemType: ShareItemType,
  id: string
): EntityRefInput | undefined {
  const type = SHARE_ITEM_TO_ENTITY_TYPE[itemType];
  if (!type || !id) return undefined;
  return { type, id };
}

export function accessInheritanceQueryKey(entity: EntityRefInput | undefined) {
  return ['access-inheritance', entity?.type ?? '', entity?.id ?? ''] as const;
}

/** Module-scope Solid Query options factory (FE-69: avoids closing over component scope). */
export function accessInheritanceQueryOptions(
  entity: EntityRefInput | undefined,
  enabled: boolean
) {
  return {
    queryKey: accessInheritanceQueryKey(entity),
    queryFn: () => {
      if (!entity) {
        throw new Error('Access inheritance query called without an entity');
      }
      return fetchAccessInheritance(entity);
    },
    enabled: enabled && Boolean(entity),
    staleTime: 0,
  };
}

export async function fetchAccessInheritance(
  entity: EntityRefInput
): Promise<AccessInheritanceState> {
  const result = await getGraphqlSoupNetworkClient()
    .query(AccessInheritanceDocument, { entity })
    .toPromise();
  if (result.error) throw result.error;
  if (!result.data)
    throw new Error('Access inheritance query returned no data');
  return result.data.user.accessInheritance;
}

export async function updateEntityAccessInheritance(
  entity: EntityRefInput,
  inheritParentAccess: boolean
): Promise<AccessInheritanceState> {
  const result = await getGraphqlSoupNetworkClient()
    .mutation(SetEntityAccessInheritanceDocument, {
      entity,
      inheritParentAccess,
    })
    .toPromise();
  if (result.error) throw result.error;
  if (!result.data) {
    throw new Error('Access inheritance mutation returned no data');
  }
  return result.data.setEntityAccessInheritance;
}
