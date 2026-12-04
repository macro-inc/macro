import { compareSoupNames } from '@app/features/soup/collection/transforms';
import { compareDateDesc } from '@core/util/date';
import type { DocumentEntity, EntityData } from '@entity';
import type { DriveSelection } from '../context/drive-source';
import type { DriveScope, DriveTab } from '../core/types';

function documentMatchesTab(
  entity: DocumentEntity,
  tab: DriveTab,
  scope: DriveScope,
  userId: string | undefined,
  hasExplicitCreatorFilter: boolean
): boolean {
  if (entity.subType?.type === 'task') return false;
  if (tab === 'shared') return Boolean(userId) && entity.ownerId !== userId;
  if (tab === 'owned' && scope === 'default' && !hasExplicitCreatorFilter) {
    return entity.ownerId === userId;
  }

  return true;
}

function entityMatchesFolder(
  entity: EntityData,
  projectId: string,
  trustMembership: boolean,
  hideProjectBackingFolders: boolean
): boolean {
  switch (entity.type) {
    case 'document':
      if (entity.subType?.type === 'task') return false;
      return entity.projectId === projectId;
    case 'project':
      if (hideProjectBackingFolders && entity.initiativeId) return false;
      return entity.projectId === projectId;
    case 'chat':
    case 'database':
    case 'form':
      return entity.projectId === projectId;
    case 'email':
      if (entity.projectId) return entity.projectId === projectId;
      // Only fetched, folder-scoped results may omit this metadata.
      return trustMembership;
    default:
      return false;
  }
}

/** Backstop location scoping for local search and normalized cache updates. */
export function driveEntityMatchesLocation(
  entity: EntityData,
  selection: DriveSelection,
  userId: string | undefined,
  options: {
    trustFolderMembership?: boolean;
    allowCrossOwnerCreatorFilter?: boolean;
    hideProjectBackingFolders?: boolean;
  } = {}
): boolean {
  const { location } = selection;
  const hideBacking = options.hideProjectBackingFolders ?? false;

  if (location.kind === 'folder') {
    if (!location.id) {
      return (
        entity.type === 'project' &&
        !(hideBacking && Boolean(entity.initiativeId))
      );
    }

    return entityMatchesFolder(
      entity,
      location.id,
      options.trustFolderMembership ?? false,
      hideBacking
    );
  }

  const hasExplicitCreatorFilter =
    Boolean(options.allowCrossOwnerCreatorFilter) &&
    (selection.facets['created-by']?.length ?? 0) > 0;

  if (entity.type === 'database' || entity.type === 'form') {
    if (
      !userId ||
      location.tab === 'recent' ||
      location.tab === 'starred' ||
      location.tab === 'trash' ||
      selection.scope === 'attachments'
    )
      return false;
    if (location.tab === 'shared') return entity.ownerId !== userId;
    return (
      selection.scope === 'all' ||
      hasExplicitCreatorFilter ||
      entity.ownerId === userId
    );
  }

  if (entity.type !== 'document') return false;

  return documentMatchesTab(
    entity,
    location.tab,
    selection.scope,
    userId,
    hasExplicitCreatorFilter
  );
}

/** Matches the server's `name` order, then newest update and descending ID. */
function compareNames(left: EntityData, right: EntityData): number {
  const names = compareSoupNames(left.name, right.name);
  if (names) return names;

  const updated = compareDateDesc(left.updatedAt, right.updatedAt);
  if (updated) return updated;
  if (left.id === right.id) return 0;

  return left.id > right.id ? -1 : 1;
}

/** Preserve recency sorting and the local-search featured prefix. */
export function orderDriveEntities(
  entities: readonly EntityData[],
  selection: DriveSelection,
  featuredIds: readonly string[]
): EntityData[] {
  const { location, sort } = selection;

  if (location.kind === 'tab' && location.tab === 'recent')
    return [...entities];

  const timestamp = (entity: EntityData) => {
    if (sort === 'created_at') return entity.sortTs ?? entity.createdAt;
    if (sort === 'viewed_at') return entity.sortTs ?? entity.viewedAt;

    return entity.sortTs ?? entity.updatedAt;
  };

  const ordered =
    sort === 'name'
      ? [...entities].sort(compareNames)
      : [...entities].sort((a, b) =>
          compareDateDesc(timestamp(a), timestamp(b))
        );

  if (featuredIds.length === 0) return ordered;

  const featured = new Set(featuredIds);

  const byId = new Map(ordered.map((entity) => [entity.id, entity]));

  const prefix = featuredIds.flatMap((id) => {
    const entity = byId.get(id);

    return entity ? [entity] : [];
  });

  return [...prefix, ...ordered.filter((entity) => !featured.has(entity.id))];
}
