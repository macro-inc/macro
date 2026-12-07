import type { SearchDocumentWire } from '@graphql-cache/index';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { HistoryItem } from '@queries/history/history';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import type { QuickAccessItem } from './types';

/** A missing Status read does not replace any cached property metadata. */
function mergeStatusProperties(
  cached: SoupProperty[] | undefined,
  status: SoupProperty[] | undefined
): SoupProperty[] | undefined {
  if (!status) return cached;
  return [
    ...(cached ?? []).filter(
      (property) => property.definition.id !== SYSTEM_PROPERTY_IDS.STATUS
    ),
    ...status.filter(
      (property) => property.definition.id === SYSTEM_PROPERTY_IDS.STATUS
    ),
  ];
}
/** Refresh optional document grants and properties only for requested task lists. */
export function historyRowsToMaterialize(
  documents: SearchDocumentWire[],
  hasCachedItem: (id: string) => boolean,
  refreshPermissions: boolean
): SearchDocumentWire[] {
  return documents.filter(({ recordKey }) => {
    if (refreshPermissions && recordKey.startsWith('GraphqlSoupDocument:'))
      return true;
    return !hasCachedItem(recordKey.slice(recordKey.indexOf(':') + 1));
  });
}

/** Keep cached names and timestamps when refreshed metadata arrives. */
export function withRefreshedDocumentPermission(
  cached: QuickAccessItem,
  historyItem: HistoryItem | undefined,
  recordKey: string,
  refreshPermissions: boolean
): QuickAccessItem {
  if (
    !refreshPermissions ||
    !recordKey.startsWith('GraphqlSoupDocument:') ||
    cached.kind !== 'entity' ||
    cached.data.type !== 'document'
  )
    return cached;

  const viewerPermission =
    historyItem?.type === 'document' ? historyItem.viewerPermission : undefined;
  const properties =
    historyItem?.type === 'document' ? historyItem.properties : undefined;
  return {
    ...cached,
    data: {
      ...cached.data,
      viewerPermission,
      properties: mergeStatusProperties(
        'properties' in cached.data ? cached.data.properties : undefined,
        properties
      ),
    },
  };
}

/** Projected metadata wins over a history snapshot without replacing its name or timestamps. */
export function documentWithProjectedPermission(
  projected: QuickAccessItem,
  cached: QuickAccessItem
): QuickAccessItem | undefined {
  if (
    projected.kind !== 'entity' ||
    projected.data.type !== 'document' ||
    cached.kind !== 'entity' ||
    cached.data.type !== 'document'
  )
    return undefined;

  return {
    ...cached,
    data: {
      ...cached.data,
      viewerPermission:
        'viewerPermission' in projected.data
          ? projected.data.viewerPermission
          : undefined,
      properties: mergeStatusProperties(
        'properties' in cached.data ? cached.data.properties : undefined,
        'properties' in projected.data ? projected.data.properties : undefined
      ),
    },
  };
}
