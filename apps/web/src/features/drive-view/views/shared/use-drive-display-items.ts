import { t } from '@app/lib/i18n';
import { arrayEquals, deepEqual } from '@core/util/compareUtils';
import type { EntityData, ProjectEntity } from '@entity';
import { createMemo } from 'solid-js';
import type { ActiveFilterChip } from '../../components/redesign/active-filter-chips';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import type {
  DriveFolderMetadata,
  DriveSharedSection,
} from '../../context/drive-source';
import { driveFolderFilter } from '../../core/drive-filters';
import {
  countDirectSubfolders,
  filterRootBrowseItems,
  orderDriveDisplayItems,
  splitOwnedAndSharedFolders,
  topLevelFolders,
} from '../../core/drive-items';
import {
  DRIVE_SHARE_SOURCE_FACET_ID,
  driveShareScopeFromFacet,
  isDirectShareProvenance,
  matchesDriveShareScope,
  partitionSharedByProvenance,
  partitionSharedBySection,
  type SharedSectionBucketId,
} from '../../core/drive-share-provenance';
import { useDriveFilters } from '../../filters/use-drive-filters';

export type DriveDisplayRow = {
  id: string;
  entity: EntityData;
  isFolder: boolean;
  subfolderCount: number;
};

/**
 * The display rows for ordered entities. A row whose entity and counts are
 * unchanged keeps its previous object, so a cache or server read that
 * returns equal records leaves the rendered rows alone.
 */
export function stableDriveDisplayRows(
  entities: readonly EntityData[],
  counts: ReadonlyMap<string, number>,
  previous: readonly DriveDisplayRow[]
): DriveDisplayRow[] {
  const previousById = new Map(previous.map((row) => [row.id, row]));
  return entities.map((entity) => {
    const isFolder = entity.type === 'project';
    const subfolderCount = isFolder ? (counts.get(entity.id) ?? 0) : 0;
    const row = previousById.get(entity.id);
    if (
      row &&
      row.isFolder === isFolder &&
      row.subfolderCount === subfolderCount &&
      deepEqual(row.entity, entity)
    )
      return row;
    return { id: entity.id, entity, isFolder, subfolderCount };
  });
}

/** A Shared with me (All) section and, when it pages on its own, its pages. */
export type DriveSharedGroup = {
  bucket: SharedSectionBucketId;
  items: DriveDisplayRow[];
  section?: DriveSharedSection;
};

export function folderToProjectEntity(
  folder: DriveFolderMetadata
): ProjectEntity {
  return {
    type: 'project',
    id: folder.id,
    name: folder.name,
    ownerId: folder.userId,
    projectId: folder.parentId ?? undefined,
    createdAt: folder.createdAt,
    updatedAt: folder.updatedAt,
  };
}

/**
 * Unifies Drive's file list and folder graph into one coherent display model:
 * - On My Drive root (Browse): shows top-level owned folders + unfiled owned files.
 * - On My Drive root (All files): shows all owned files flat with folder paths.
 * - On Shared with me: includes shared folders alongside shared files.
 * - On Drive root folder view (`folder/null`): shows top-level folders cleanly.
 * - Inside any folder: shows direct subfolders + files, ordered with Folders first.
 */
export function useDriveDisplayItems() {
  const { state, source, sidebar, actions } = useDriveView();
  const { preferences, agents, shareProvenance, today } = useDriveRedesign();
  const filters = useDriveFilters();

  const shareScope = () =>
    driveShareScopeFromFacet(state.value().facets[DRIVE_SHARE_SOURCE_FACET_ID]);

  const foldersById = createMemo(() => {
    const map = new Map<string, DriveFolderMetadata>();
    for (const folder of sidebar.folders()) {
      map.set(folder.id, folder);
    }
    return map;
  });

  const subfolderCounts = createMemo(() =>
    countDirectSubfolders(sidebar.folders())
  );

  const partitionedFolders = createMemo(() =>
    splitOwnedAndSharedFolders(sidebar.folders(), actions.userId())
  );

  const isSearching = () => state.value().search.trim().length > 0;
  const hasFilters = () => filters.activeCount() > 0;

  const isMyDriveRoot = () => {
    const loc = state.value().location;
    return (
      (loc.kind === 'tab' && loc.tab === 'owned') ||
      (loc.kind === 'folder' && loc.id === null)
    );
  };

  const isRecentTab = () => {
    const loc = state.value().location;
    return loc.kind === 'tab' && loc.tab === 'recent';
  };

  const isSharedTab = () => {
    const loc = state.value().location;
    return loc.kind === 'tab' && loc.tab === 'shared';
  };

  const items = createMemo<DriveDisplayRow[]>(
    (previous) => {
      const loc = state.value().location;
      const searching = isSearching();
      const filtered = hasFilters();
      const counts = subfolderCounts();

      const rawEntities: EntityData[] = source.items().map((row) => row.entity);
      const seen = new Set(rawEntities.map((entity) => entity.id));

      const folderFilter = driveFolderFilter(
        state.value(),
        {
          userId: actions.userId(),
          myAgentIds: agents?.myAgentIds(),
          teamAgentIds: agents?.teamAgentIds(),
        },
        today
      );
      const excludesFoldersByFilter = folderFilter.excludesFolders;
      const creatorFilters = state.value().facets['created-by'] ?? [];

      // Synthesize top-level folders where Soup's legacy tab query omits them.
      const extraFolders: ProjectEntity[] = [];
      const addFolders = (folders: readonly DriveFolderMetadata[]) => {
        for (const folder of folders) {
          if (seen.has(folder.id)) continue;
          if (!folderFilter.matches(folder)) continue;
          seen.add(folder.id);
          extraFolders.push(folderToProjectEntity(folder));
        }
      };

      if (loc.kind === 'tab' && loc.tab === 'owned') {
        const showFolders =
          !excludesFoldersByFilter &&
          (preferences.rootMode() === 'browse' || searching || filtered);
        if (showFolders) {
          const pool =
            creatorFilters.length > 0
              ? sidebar.folders()
              : partitionedFolders().owned;
          const candidates =
            searching || filtered ? pool : topLevelFolders(pool);
          addFolders(candidates);
        }
      } else if (loc.kind === 'tab' && loc.tab === 'shared') {
        if (!excludesFoldersByFilter) {
          const currentShareScope = shareScope();
          const candidates = folderFilter.flattens
            ? partitionedFolders().shared
            : topLevelFolders(partitionedFolders().shared);
          addFolders(
            currentShareScope === 'all'
              ? candidates
              : candidates.filter((folder) =>
                  matchesDriveShareScope(
                    currentShareScope,
                    shareProvenance?.get({ type: 'project', id: folder.id }),
                    false
                  )
                )
          );
        }
      } else if (loc.kind === 'folder' && loc.id === null) {
        // Replace the flattened all-depth legacy dump with top-level folders only.
        const topIds = new Set(
          topLevelFolders(sidebar.folders()).map((folder) => folder.id)
        );
        const topOnly = rawEntities.filter(
          (entity) => entity.type !== 'project' || topIds.has(entity.id)
        );
        const orderedTop = orderDriveDisplayItems(topOnly, {
          foldersFirst: preferences.foldersFirst(),
          sort: state.value().sort,
          direction: preferences.sortDirection(),
        });
        return stableDriveDisplayRows(orderedTop, counts, previous);
      }

      let combined: EntityData[] = [...extraFolders, ...rawEntities];

      if (loc.kind === 'tab' && loc.tab === 'shared') {
        const currentShareScope = shareScope();
        if (currentShareScope !== 'all') {
          combined = combined.filter((entity) => {
            const provenance = shareProvenance?.get(entity);
            // Soup's shareSource literal already narrowed the listed documents,
            // databases and forms. Text search has no share-source filter, so a
            // searched document, like a folder from the folder graph, waits for
            // its provenance.
            const fallback =
              entity.type === 'database' ||
              entity.type === 'form' ||
              (entity.type === 'document' && !searching);
            return matchesDriveShareScope(
              currentShareScope,
              provenance,
              fallback
            );
          });
        }
      }

      if (loc.kind === 'tab' && loc.tab === 'owned') {
        combined = filterRootBrowseItems(
          combined,
          preferences.rootMode(),
          searching || filtered
        );
      }

      // Recent keeps strict server recency order (touched_by_me).
      const ordered = isRecentTab()
        ? combined
        : orderDriveDisplayItems(combined, {
            foldersFirst: preferences.foldersFirst(),
            sort: state.value().sort,
            direction: preferences.sortDirection(),
          });

      return stableDriveDisplayRows(ordered, counts, previous);
    },
    [],
    { equals: arrayEquals }
  );

  const activeFilterChips = createMemo<ActiveFilterChip[]>(() => {
    const chips: ActiveFilterChip[] = [];
    const { scope, facets } = state.value();
    const groups = filters.groups();

    if (scope === 'all') {
      chips.push({
        key: 'scope:all',
        groupLabel: t('drive.columnKind'),
        valueLabel: t('drive.filterScopeAll'),
        onRemove: () => state.setScope('default'),
      });
    } else if (scope === 'attachments') {
      chips.push({
        key: 'scope:attachments',
        groupLabel: t('drive.columnKind'),
        valueLabel: t('drive.filterScopeAttachments'),
        onRemove: () => state.setScope('default'),
      });
    }

    const labelFor = (groupId: string, optionId: string) => {
      const group = groups.find((entry) => entry.id === groupId);
      const option = group?.options.find((entry) => entry.id === optionId);
      return option?.label ?? optionId;
    };

    for (const id of facets.type ?? []) {
      chips.push({
        key: `type:${id}`,
        groupLabel: t('drive.filterTypeLabel'),
        valueLabel: labelFor('type', id),
        onRemove: () => state.setFacetSelected('type', id, false),
      });
    }

    for (const id of facets.tags ?? []) {
      chips.push({
        key: `tags:${id}`,
        groupLabel: t('drive.filterTagLabel'),
        valueLabel: labelFor('tags', id),
        onRemove: () =>
          state.setTags((facets.tags ?? []).filter((value) => value !== id)),
      });
    }

    for (const id of facets['created-by'] ?? []) {
      chips.push({
        key: `created-by:${id}`,
        groupLabel: t('drive.filterCreatorLabel'),
        valueLabel: filters.creatorLabel(id),
        onRemove: () => state.setFacetSelected('created-by', id, false),
      });
    }

    for (const id of facets.modified ?? []) {
      chips.push({
        key: `modified:${id}`,
        groupLabel: t('drive.filterModifiedLabel'),
        valueLabel: labelFor('modified', id),
        onRemove: () => state.setFacetSelected('modified', id, false),
      });
    }

    return chips;
  });

  // A scoped Shared with me list hides rows until their provenance arrives,
  // so it is empty for good only once every read has answered.
  const isScopedShared = () => isSharedTab() && shareScope() !== 'all';
  const isAwaitingShareProvenance = () =>
    isScopedShared() && (shareProvenance?.isLoading() ?? false);
  const shareProvenanceFailed = () =>
    isScopedShared() && (shareProvenance?.hasError() ?? false);
  const refreshShareProvenance = () => shareProvenance?.refresh();

  // The All tab's sections. Each section's documents, databases and forms
  // come from its own server query, which pages on its own; shared folders,
  // listed from the folder tree, join theirs once their provenance arrives.
  // A text search has no share-source filter, so its results are sorted by
  // provenance and shown in sections once any has arrived.
  const sharedGroups = createMemo<{
    groups: DriveSharedGroup[];
    sectioned: boolean;
  }>(() => {
    if (!isSharedTab() || shareScope() !== 'all') {
      return { groups: [], sectioned: false };
    }
    const sections = source.sharedSections?.();
    if (!sections) {
      const partitioned = partitionSharedByProvenance(items(), (row) =>
        shareProvenance?.get(row.entity)
      );
      return {
        groups: partitioned.groups,
        sectioned: partitioned.hasResolvedProvenance,
      };
    }
    const sectionOf = (row: DriveDisplayRow): SharedSectionBucketId => {
      if (!row.isFolder) {
        const listed = sections.find((section) => section.has(row.id));
        if (listed) return listed.scope;
      }
      const provenance = shareProvenance?.get(row.entity);
      if (!provenance) return 'pending';
      return isDirectShareProvenance(provenance) ? 'direct' : 'team_or_channel';
    };
    const groups = partitionSharedBySection(items(), sectionOf).flatMap(
      (group): DriveSharedGroup[] => {
        const section = sections.find((entry) => entry.scope === group.bucket);
        // A section with nothing listed and nothing left to load is hidden;
        // one whose read failed stays, with its Try again.
        if (
          section &&
          group.items.length === 0 &&
          !section.hasMore() &&
          !section.isLoading() &&
          !section.failed()
        )
          return [];
        return [{ ...group, section }];
      }
    );
    return { groups, sectioned: true };
  });

  // Sections keyed by bucket, so a section stays mounted as its rows change.
  const sharedBuckets = createMemo(
    () => sharedGroups().groups.map((group) => group.bucket),
    [],
    {
      equals: (previous, next) =>
        previous.length === next.length &&
        previous.every((bucket, index) => bucket === next[index]),
    }
  );
  const sharedGroup = (bucket: SharedSectionBucketId) =>
    sharedGroups().groups.find((group) => group.bucket === bucket);
  // Sections that page on their own show their own Load more instead of the
  // list's.
  const pagesBySection = () =>
    sharedGroups().sectioned && Boolean(source.sharedSections?.());

  return {
    items,
    sharedGroups,
    sharedBuckets,
    sharedGroup,
    pagesBySection,
    shareScope,
    isAwaitingShareProvenance,
    shareProvenanceFailed,
    refreshShareProvenance,
    foldersById,
    subfolderCounts,
    partitionedFolders,
    activeFilterChips,
    isSearching,
    hasFilters,
    isMyDriveRoot,
    isRecentTab,
    isSharedTab,
    filters,
  };
}
