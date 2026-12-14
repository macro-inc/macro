import { listOwnedSlotName } from '@app/components/list';
import { createFavoritesUnread } from '@app/features/favorites/favorites-unread';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { openProject } from '@app/features/projects/open-project';
import { ProjectShareLauncher } from '@app/features/projects/project-share';
import { Projects } from '@app/features/projects/projects';
import {
  type FacetSelection,
  useSoupListNavigationHotkeys,
} from '@app/features/soup';
import { ViewTour } from '@app/features/tours/ViewTour';
import type { TutorialId } from '@app/features/video-tutorials';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  useSplitPanelOrThrow,
  withSplitPanelOwner,
} from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import {
  enableDriveRedesign,
  enableProjectFolders,
} from '@core/constant/featureFlags';
import { useIsAuthenticated, useUserId } from '@core/context/user';
import { createOpenTracker } from '@core/internal/open-tracker';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type KnownFolder,
  KnownFoldersProvider,
  ListEntityMetadataQueryProvider,
} from '@entity';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { useDropDeletedTags } from '@property/tags/drop-deleted-tags';
import { useTagSets, useTagSetsReady } from '@property/tags/tag-sets-context';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '@service-storage/graphql-soup-transport';
import { startOfDay } from 'date-fns';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  Show,
  Suspense,
  untrack,
} from 'solid-js';
import { DriveProvider } from './context/drive-context';
import { DriveRedesignProvider } from './context/drive-redesign-context';
import { driveFolderFilter, isDriveCreatorPreset } from './core/drive-filters';
import {
  splitOwnedAndSharedFolders,
  topLevelFolders,
} from './core/drive-items';
import { DRIVE_SHARE_SOURCE_FACET_ID } from './core/drive-share-provenance';
import { filterBackingFolders } from './core/folder-tree';
import { driveLocationKey } from './core/location-label';
import {
  DriveDetailNavigationProvider,
  useDriveDetailNavigation,
} from './drive-detail-navigation';
import { createDriveHostActions } from './drive-host-actions';
import { DriveRedesignEntry } from './drive-redesign-entry';
import { createDriveRedesignHost } from './drive-redesign-host';
import { DriveViewSkeleton } from './drive-view-skeleton';
import { createDriveActiveSelection } from './primitives/drive-browse-state';
import { createDriveInlineEdit } from './primitives/drive-inline-edit';
import {
  createDriveList,
  parseDriveListSnapshot,
} from './primitives/drive-list';
import { createOptimisticFoldersController } from './primitives/drive-optimistic-folders';
import {
  createDriveRouteState,
  createDriveViewState,
  type DriveRouteState,
} from './primitives/drive-route-state';
import { createDriveState } from './primitives/drive-state';
import { createDriveViewPreferences } from './primitives/drive-view-preferences';
import { useDriveAgents } from './primitives/use-drive-agents';
import { createDriveDataSource } from './queries/drive-data-source';
import { createDriveFolderContentsSource } from './queries/drive-folder-contents';
import {
  createDriveShareProvenanceSource,
  graphqlDriveShareProvenanceCacheRead,
  graphqlDriveShareProvenanceRead,
} from './queries/drive-share-provenance';
import { createDriveSidebarSource } from './queries/drive-sidebar-source';
import { createDriveTrashSource } from './queries/drive-trash';
import { documentsTour } from './tour';
import { DriveWorkspace } from './views/drive-workspace';
import { SignedOutDriveWorkspace } from './views/signed-out-drive-workspace';

export type DriveViewProps = { initialFacets?: FacetSelection };

/** Constructs production sources and injects app capabilities into the workspace. */
function DriveComposition(props: { route: DriveRouteState }) {
  const panel = useSplitPanelOrThrow();
  const layout = useSplitLayout();
  const navigation = useDriveDetailNavigation();
  const userId = useUserId();
  // Docs, and the Blocks listed in Drive that are rolled out to this person.
  const tutorials = () => {
    const ids: TutorialId[] = ['docs', 'spreadsheets', 'databases'];

    return ids;
  };
  const notificationSource = useGlobalNotificationSource();
  const authenticated = useIsAuthenticated();
  const tagSets = useTagSets();
  const tagSetsReady = useTagSetsReady();
  const redesignFlag = useFeatureFlag(enableDriveRedesign);
  const isRedesignEnabled = () =>
    !redesignFlag().loading && redesignFlag().enabled;
  const projectFoldersFlag = useFeatureFlag(enableProjectFolders);
  const isProjectFoldersEnabled = () =>
    !projectFoldersFlag().loading && projectFoldersFlag().enabled;
  const view = createDriveViewState(props.route, () => list.reset());
  const isDedicatedRedesignTab = (
    location: ReturnType<typeof view.value>['location']
  ) =>
    location.kind === 'tab' &&
    (location.tab === 'starred' || location.tab === 'trash');
  // The redesign's Starred and Trash routes wait for the flag behind a
  // skeleton; everywhere else Drive shows the legacy workspace until it loads.
  const showsFlagSkeleton = () =>
    redesignFlag().loading && isDedicatedRedesignTab(view.value().location);
  // Flag-off Drive reads the legacy view: no redesign-only tabs, and none of
  // the redesign's filters a link may carry (Modified, creator presets, the
  // Shared with me share source), which legacy menus could not clear.
  const viewState = () => {
    const current = view.value();
    if (isRedesignEnabled()) return current;
    const location = isDedicatedRedesignTab(current.location)
      ? { kind: 'tab' as const, tab: 'owned' as const }
      : current.location;
    const {
      [DRIVE_SHARE_SOURCE_FACET_ID]: shareSource,
      modified,
      ...facets
    } = current.facets;
    const creators = facets['created-by'];
    const legacyCreators = creators?.filter((id) => !isDriveCreatorPreset(id));
    if (
      location === current.location &&
      shareSource === undefined &&
      modified === undefined &&
      legacyCreators?.length === creators?.length
    ) {
      return current;
    }
    if (creators) {
      if (legacyCreators?.length) facets['created-by'] = legacyCreators;
      else delete facets['created-by'];
    }
    return { ...current, location, facets };
  };
  const selectedTags = createMemo(() => viewState().facets.tags ?? [], [], {
    equals: (previous, next) =>
      previous.length === next.length &&
      previous.every((id, index) => id === next[index]),
  });
  // Replaces the history entry and leaves the list and any open item alone,
  // as the unavailable-folder correction below does.
  useDropDeletedTags({
    selected: selectedTags,
    remove: (deleted) =>
      view.update(
        {
          ...view.value(),
          facets: {
            ...view.value().facets,
            tags: selectedTags().filter((id) => !deleted.includes(id)),
          },
        },
        { replace: true }
      ),
  });
  const searchText = () => viewState().search;
  const selection = () => ({ ...viewState(), search: searchText() });
  // Only the legacy sidebar lists databases; neither the redesign's nor the
  // skeleton does.
  const rawSidebar = createDriveSidebarSource({
    databases: () => !isRedesignEnabled() && !showsFlagSkeleton(),
  });
  // Only the redesign creates folders optimistically; legacy Drive lists the
  // server's folders as before.
  const optimisticFolders = createOptimisticFoldersController(
    rawSidebar.folders
  );
  const sidebar = {
    ...rawSidebar,
    folders: () =>
      filterBackingFolders(
        isRedesignEnabled()
          ? optimisticFolders.folders()
          : rawSidebar.folders(),
        isProjectFoldersEnabled()
      ),
  };
  const agents = useDriveAgents(userId, isRedesignEnabled);
  // Rows show their folder's path from the folders the sidebar already holds.
  const knownFolders = createMemo(
    () =>
      new Map<string, KnownFolder>(
        sidebar.folders().map((folder) => [
          folder.id,
          {
            id: folder.id,
            name: folder.name,
            parentId: folder.parentId,
            ownerId: folder.userId,
          },
        ])
      )
  );
  // The redesign's view preferences; the list reads its sort direction.
  const preferences = createDriveViewPreferences();
  const source = withSplitPanelOwner(listOwnedSlotName('data-source'), () =>
    createDriveDataSource({
      selection,
      redesignEnabled: isRedesignEnabled,
      hideProjectBackingFolders: () => !isProjectFoldersEnabled(),
      sortDirection: preferences.sortDirection,
      userId,
      myAgentIds: agents.myAgentIds,
      teamAgentIds: agents.teamAgentIds,
      tagSets,
      tagSetsReady,
      notificationSource,
      cacheHost: getGraphqlSoupCacheHost,
      projectionSupported: graphqlSoupProjectionSupported,
    })
  );
  usePending('drive.items', source.isLoading);
  const today = startOfDay(new Date());
  // One provenance read serves both Drives. The redesign also lists the
  // viewer's shared folders on Shared with me, so it reads theirs too.
  const shareProvenance = createDriveShareProvenanceSource({
    enabled: () => {
      const location = selection().location;
      return location.kind === 'tab' && location.tab === 'shared';
    },
    entities: () => {
      const rows = source.items().map((row) => row.entity);
      if (!isRedesignEnabled()) return rows;
      const shared = splitOwnedAndSharedFolders(
        sidebar.folders(),
        userId()
      ).shared;
      // Read provenance only for the shared folders the list can show: the
      // display model applies the same rule before the share-source filter.
      const folderFilter = driveFolderFilter(
        selection(),
        {
          userId: userId(),
          myAgentIds: agents.myAgentIds(),
          teamAgentIds: agents.teamAgentIds(),
        },
        today
      );
      const listed = folderFilter.excludesFolders
        ? []
        : (folderFilter.flattens ? shared : topLevelFolders(shared)).filter(
            folderFilter.matches
          );
      const folders = listed.map((folder) => ({
        type: 'project' as const,
        id: folder.id,
      }));
      return [...folders, ...rows];
    },
    folders: isRedesignEnabled,
    read: graphqlDriveShareProvenanceRead(getGraphqlSoupClient),
    readCached: graphqlDriveShareProvenanceCacheRead(getGraphqlSoupCacheHost),
  });
  const actions = createDriveHostActions({
    projectId: () => state.projectId(),
    selectFolder: (id) => state.selectFolder(id),
  });
  const list = withSplitPanelOwner(listOwnedSlotName('controller'), () =>
    createDriveList({
      source,
      initial: parseDriveListSnapshot(
        panel.handle.content().state?.['drive.listState']
      ),
      onActivate: (row, metadata) =>
        actions.openEntity(
          row.entity,
          metadata?.event,
          undefined,
          metadata?.newSplit
        ),
    })
  );
  const state = createDriveState({
    state: viewState,
    setState: view.setValue,
    folders: sidebar.folders,
    list,
    showList: () => {
      navigation.clear();
    },
  });

  createOpenTracker('project', () => {
    const location = view.value().location;
    if (location.kind !== 'folder' || !location.id) return undefined;
    return knownFolders().has(location.id) ? location.id : undefined;
  });

  createEffect(
    on(
      () => {
        const location = view.value().location;
        if (
          sidebar.foldersLoading() ||
          sidebar.foldersError() ||
          location.kind !== 'folder' ||
          !location.id
        )
          return;
        return sidebar.folders().some((folder) => folder.id === location.id)
          ? undefined
          : location.id;
      },
      (unavailableFolderId) => {
        if (!unavailableFolderId) return;
        view.update(
          {
            ...view.value(),
            location: { kind: 'folder', id: null },
            scope: 'default',
            search: '',
            facets: {},
          },
          { replace: true }
        );
        toast.alert(t('drive.folderUnavailable'), {
          subtext: t('drive.folderUnavailableDescription'),
        });
      }
    )
  );

  onCleanup(
    panel.handle.registerEntryStateCaptor('drive.returnFolderName', () => {
      const location = view.value().location;
      if (location.kind !== 'folder') return undefined;
      return sidebar.folders().find((folder) => folder.id === location.id)
        ?.name;
    })
  );
  onCleanup(
    panel.handle.registerEntryStateCaptor('drive.listState', list.snapshot)
  );

  withSplitPanelOwner(listOwnedSlotName('navigation-hotkeys'), () => {
    useSoupListNavigationHotkeys({
      splitHotkeyScope: panel.splitHotkeyScope,
      viewId: 'documents',
      dataSource: source,
      controller: list.controller,
      handle: panel.handle,
      openEntityInSplit: (entity, options) => {
        markRowNotificationsSeenOnOpen(entity, notificationSource);
        fireAndForget(
          openEntityInSplitFromUnifiedList(entity, {
            splitHandle: panel.handle,
            ...options,
          }),
          'open-entity-in-split'
        );
      },
    });
  });
  // A file opened inside Drive names the split; a language change renames it
  // only while it still shows Drive's own label.
  let driveName: string | undefined;
  createEffect(() => {
    const name = t('nav.drive');
    const shown = untrack(() => panel.handle.displayName());
    if (driveName === undefined || shown === driveName) {
      panel.handle.setDisplayName(name);
    }
    driveName = name;
  });

  // If the redesign flag is explicitly off (e.g. rollback or shared bookmark),
  // rewrite dedicated /drive/starred or /drive/trash URLs to My Files while
  // preserving any open file detail, trail state, and search parameters.
  createEffect(() => {
    const flag = redesignFlag();
    if (flag.loading || flag.enabled) return;
    const current = view.value();
    if (!isDedicatedRedesignTab(current.location)) return;
    props.route.replaceLocationPreservingDetail({ kind: 'tab', tab: 'owned' });
  });

  function DriveRedesignBoundary() {
    const locationKey = createMemo(() =>
      driveLocationKey(selection().location)
    );
    const inlineEdit = createDriveInlineEdit({
      visit: createMemo(on(locationKey, () => ({}))),
    });
    const trash = createDriveTrashSource(() => {
      const loc = selection().location;
      return loc.kind === 'tab' && loc.tab === 'trash';
    });
    const [sharingInitiativeId, setSharingInitiativeId] =
      createSignal<string>();
    const { host, undo } = createDriveRedesignHost({
      userId,
      projectId: () => state.projectId(),
      folders: sidebar.folders,
      items: source.items,
      baseActions: actions,
      optimisticFolders,
      onOpenCreateProject: (parentFolderId) => {
        layout.popoverSplit({
          type: 'component',
          id: 'project-compose',
          params: {
            initialDraft: {
              name: '',
              description: '',
              shareWithTeam: true,
              properties: [],
              parentFolderId,
            },
          },
        });
      },
      onOpenInProjects: (initiativeId, section = 'overview', newSplit) => {
        openProject(layout, initiativeId, { section, newSplit });
      },
      onShareInitiative: (initiativeId) => setSharingInitiativeId(initiativeId),
      onProjectDeleted: (initiativeId) => {
        const current = sidebar
          .folders()
          .find((folder) => folder.id === state.projectId());
        if (current?.initiativeId === initiativeId) {
          if (current.parentId) state.selectFolder(current.parentId);
          else state.selectTab('owned');
        }
      },
    });
    const activeSelection = createDriveActiveSelection();
    let focusSearchHandler: (() => void) | undefined;

    const createFolderContents = (folderId: Accessor<string | null>) =>
      createDriveFolderContentsSource({
        folderId,
        sort: () => selection().sort,
        sortDirection: preferences.sortDirection,
        userId,
        tagSets,
        tagSetsReady,
        notificationSource,
      });

    return (
      <DriveRedesignProvider
        value={{
          preferences,
          inlineEdit,
          undo,
          trash,
          host,
          agents,
          userName: (userId) => getDisplayName(tryMacroId(userId)),
          shareProvenance,
          today,
          createFolderContents,
          createFavoritesUnread: (favorites) =>
            createFavoritesUnread({
              favorites,
              authenticated,
              source: notificationSource,
            }),
          ...activeSelection,
          focusSearch: () => focusSearchHandler?.(),
          registerFocusSearch: (handler) => {
            focusSearchHandler = handler;
            return () => {
              if (focusSearchHandler === handler) {
                focusSearchHandler = undefined;
              }
            };
          },
        }}
      >
        <DriveRedesignEntry tour={<ViewTour tour={documentsTour} />} />
        <Show when={sharingInitiativeId()} keyed>
          {(initiativeId) => (
            <Projects>
              <ProjectShareLauncher
                projectId={initiativeId}
                onClose={() => setSharingInitiativeId(undefined)}
              />
            </Projects>
          )}
        </Show>
      </DriveRedesignProvider>
    );
  }

  return (
    <DriveProvider
      value={{
        state: { ...state, value: selection },
        source,
        list,
        sidebar,
        shareProvenance,
        actions,
        tutorials,
        redesignEnabled: isRedesignEnabled,
        projectFoldersEnabled: isProjectFoldersEnabled,
      }}
    >
      <KnownFoldersProvider value={knownFolders}>
        <Show when={!showsFlagSkeleton()} fallback={<DriveViewSkeleton />}>
          <Show
            when={isRedesignEnabled()}
            fallback={
              <DriveWorkspace tour={<ViewTour tour={documentsTour} />} />
            }
          >
            <DriveRedesignBoundary />
          </Show>
        </Show>
      </KnownFoldersProvider>
    </DriveProvider>
  );
}

/** Public details use the same viewer without constructing private Drive sources. */
export function SignedOutDriveView() {
  const route = createDriveRouteState(() => undefined);
  return (
    <DriveDetailNavigationProvider location={route.location}>
      <SignedOutDriveWorkspace />
    </DriveDetailNavigationProvider>
  );
}

export function DriveView(props: DriveViewProps) {
  const route = createDriveRouteState(() => props.initialFacets);
  return (
    <DriveDetailNavigationProvider location={route.location}>
      <ListEntityMetadataQueryProvider>
        <Suspense fallback={<DriveViewSkeleton />}>
          <DriveComposition route={route} />
        </Suspense>
      </ListEntityMetadataQueryProvider>
    </DriveDetailNavigationProvider>
  );
}
