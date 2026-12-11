import type { SoupPropertyWithOptions } from '@entity/types/entity';
import {
  type CacheHost,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { mapGraphqlProperties } from '@queries/soup/graphql/record-fields';
import { GraphqlDocumentQuickAccessPropertiesFragmentDoc } from '@service-storage/graphql/generated/graphql';

/** Optional task properties cannot make a complete cached name row disappear. */
export async function readTaskPickerProperties(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[]
): Promise<Map<string, SoupPropertyWithOptions[]>> {
  const keys = documents
    .filter(
      ({ bucket, recordKey }) =>
        bucket === 'task' && recordKey.startsWith('GraphqlSoupDocument:')
    )
    .map(({ recordKey }) => recordKey);
  const propertiesByKey = new Map<string, SoupPropertyWithOptions[]>();
  if (!keys.length) return propertiesByKey;

  try {
    const { records } = await readRecordsByKeys(
      cacheHost,
      selectRecords(GraphqlDocumentQuickAccessPropertiesFragmentDoc),
      keys
    );
    for (const { recordKey, record } of records) {
      const statuses: SoupPropertyWithOptions[] = [];
      for (const property of record.properties) {
        if (property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.STATUS)
          continue;
        const value =
          property.value?.__typename === 'GraphqlSelectOptionPropertyValue'
            ? property.value
            : null;
        statuses.push(...mapGraphqlProperties([{ ...property, value }]));
      }
      propertiesByKey.set(recordKey, statuses);
    }
  } catch {
    // Unavailable optional metadata leaves the task's name row intact.
  }
  return propertiesByKey;
}
