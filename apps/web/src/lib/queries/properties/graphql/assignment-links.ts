import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import type { CacheHost } from '@graphql-cache/host/types';
import {
  type OptimisticUpdate,
  remove,
  selectRecord,
  update,
  upsertByField,
} from '@graphql-cache/index';
import type { PropertyTargetEntityType } from '@service-properties/generated/schemas/propertyTargetEntityType';
import type { SoupPropertyFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { PropertyAssignmentParentFragmentDoc } from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';

/**
 * Link one assignment directly to its normalized parent, independent of cached
 * list/detail queries. The durable recipe resolves the server assignment ID on
 * commit and still applies when the parent exists only in cold storage.
 */
function propertyParent(
  entityType: PropertyTargetEntityType,
  entityId: string
) {
  const typename = match(entityType)
    .with('DOCUMENT', () => 'GraphqlSoupDocument' as const)
    .with('CHAT', () => 'GraphqlSoupChat' as const)
    .with('PROJECT', () => 'GraphqlSoupProject' as const)
    .with('INITIATIVE', () => 'GraphqlSoupInitiative' as const)
    .with('THREAD', () => 'GraphqlSoupEmailThread' as const)
    .with('CHANNEL', () => 'GraphqlSoupChannel' as const)
    .with('CALL_RECORD', () => 'GraphqlSoupCall' as const)
    .with('COMPANY', () => 'GraphqlSoupCrmCompany' as const)
    .with('CONTACT', () => 'GraphqlSoupCrmContact' as const)
    .with('DATABASE_ROW', () => 'GraphqlSoupDatabaseRow' as const)
    .with('USER', () => undefined)
    .exhaustive(() => undefined);
  return typename
    ? selectRecord(PropertyAssignmentParentFragmentDoc, {
        __typename: typename,
        id: entityId,
      }).field('properties')
    : undefined;
}

/** Strict record-rooted patches require a cached parent relation at enqueue. */
export async function buildPropertyAssignmentLinks(
  entityType: PropertyTargetEntityType,
  entityId: string,
  properties: readonly Pick<
    SoupPropertyFieldsFragment,
    'id' | 'propertyDefinitionId'
  >[],
  host: Pick<CacheHost, 'readRecordsByKeys'> | undefined
): Promise<OptimisticUpdate[]> {
  const parent = propertyParent(entityType, entityId);
  if (
    !parent?.recordRoot ||
    !host?.readRecordsByKeys ||
    properties.length === 0
  )
    return [];
  try {
    const result = await readRecordsByKeys(
      host,
      selectRecords(PropertyAssignmentParentFragmentDoc),
      [parent.recordRoot.entityKey]
    );
    if (result.records.length === 0) return [];
  } catch {
    // A targeted post-commit read repairs cold parents without blocking the save.
    return [];
  }
  return properties.map((property) =>
    upsertByField(parent, {
      entity: { __typename: 'GraphqlProperty', id: property.id },
      whereField: 'propertyDefinitionId',
      equals: property.propertyDefinitionId,
    })
  );
}

/** Remove only this assignment; rollback restores the original parent link. */
export function buildPropertyRemovalLinks(
  entityType: PropertyTargetEntityType,
  entityId: string,
  propertyId: string
): OptimisticUpdate[] {
  const parent = propertyParent(entityType, entityId);
  return parent
    ? [
        update(
          parent,
          remove({ __typename: 'GraphqlProperty', id: propertyId })
        ),
      ]
    : [];
}
