import type { SearchDocumentWire } from '@graphql-cache/index';
import type { HistoryItem } from '@queries/history/history';
import type { QuickAccessItem } from './types';

/** Refresh document grants only when requested; other cached rows need no read. */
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

/** Keep cached names and timestamps when a refreshed grant arrives. */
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
  return { ...cached, data: { ...cached.data, viewerPermission } };
}

/** The projected grant wins over a history snapshot without replacing its metadata. */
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
    },
  };
}
