import { createDragAutoScroll } from '@app/components/drag-drop/create-drag-auto-scroll';
import {
  CollapsibleSection,
  SearchBar,
  ViewSidebar,
} from '@app/components/view-shell';
import { SIDEBAR_SECTION_DRAG_TYPE } from '@app/components/view-shell/core/section-order';
import { ConnectorImportSidebar } from '@app/features/connector-import/connector-import';
import { FavoriteContextMenu } from '@app/features/favorites/FavoriteContextMenu';
import { FavoriteIcon } from '@app/features/favorites/FavoriteIcon';
import { FavoriteUnreadIndicator } from '@app/features/favorites/FavoriteUnreadIndicator';
import { createFolderDropTargets } from '@app/features/next-soup/actions';
import { SidebarRoutineSuggestions } from '@app/features/routine-suggestions/routine-suggestions';
import { TutorialSidebarItem } from '@app/features/video-tutorials';
import { t } from '@app/lib/i18n';
import { useFavoriteDisplayName } from '@app/util/favorites';
import { ScrollArea } from '@core/component/ScrollArea';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import { fireAndForget } from '@core/util/fireAndForget';
import { EntityIcon } from '@entity/extractors/entity-icon';
import FolderIcon from '@icon/system/regular/folder.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { useDragDropContext } from '@thisbeyond/solid-dnd';
import { Button, cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { DriveNavigation } from '../components/drive-navigation';
import { FolderTree } from '../components/folder-tree';
import { useDriveView } from '../context/drive-context';
import { buildFolderTree, filterFolderTree } from '../core/folder-tree';
import { DriveCreateMenu } from '../drive-create-menu';
import { DriveLocationMenu } from '../drive-location-menu';

/** Past this many databases, the section scrolls within its own height. */
const DATABASE_SCROLL_THRESHOLD = 10;

function DriveDatabases(props: { onNavigate?: () => void }) {
  const { sidebar, actions } = useDriveView();
  const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();
  createScrollTopFade(scrollRoot);

  return (
    <ScrollArea.Root
      class={cn(
        'w-full',
        cn(
          sidebar.databases().length > DATABASE_SCROLL_THRESHOLD &&
            'max-h-[calc(10*var(--sidebar-row-height)+9*var(--sidebar-row-gap))] touch:max-h-[calc(10*2.75rem+9*var(--sidebar-row-gap))]'
        )
      )}
    >
      <ScrollArea.Viewport ref={setScrollRoot} class="flex-auto">
        <div>
          <ViewSidebar.Nav aria-label={t('drive.databases')}>
            <For each={sidebar.databases()}>
              {(database) => (
                <ViewSidebar.Item
                  title={database.name}
                  onClick={(event) => {
                    actions.openShortcut(database, event);
                    props.onNavigate?.();
                  }}
                >
                  <ViewSidebar.Icon>
                    <span class="size-4">
                      <EntityIcon entity={database} />
                    </span>
                  </ViewSidebar.Icon>
                  <span class="truncate">{database.name}</span>
                </ViewSidebar.Item>
              )}
            </For>
          </ViewSidebar.Nav>
          <Show when={sidebar.databasesError()}>
            <div class="p-3 text-sm text-ink-muted">
              {t('drive.databasesLoadFailed')}
              <Button
                variant="ghost"
                onClick={() =>
                  fireAndForget(sidebar.retryDatabases(), 'drive-view')
                }
              >
                {t('drive.tryAgain')}
              </Button>
            </div>
          </Show>
        </div>
      </ScrollArea.Viewport>
      <ScrollArea.Scrollbar />
    </ScrollArea.Root>
  );
}

function DriveFavorite(props: { favorite: Favorite; onNavigate?: () => void }) {
  const { actions } = useDriveView();

  const name = useFavoriteDisplayName(props.favorite);

  return (
    <FavoriteContextMenu favorite={props.favorite} triggerClass="block">
      <ViewSidebar.Item
        title={name()}
        onClick={(event) => {
          actions.openFavorite(props.favorite, name(), event);
          props.onNavigate?.();
        }}
      >
        <ViewSidebar.Icon>
          <FavoriteIcon favorite={props.favorite} class="size-4" />
        </ViewSidebar.Icon>
        <span class="truncate">{name()}</span>
        <FavoriteUnreadIndicator favorite={props.favorite} />
      </ViewSidebar.Item>
    </FavoriteContextMenu>
  );
}

/** Also used by the narrow-layout navigation menu. */
export function DriveSidebarContent(props: { onNavigate?: () => void }) {
  const { state, sidebar } = useDriveView();

  // Rows here live in the same split as the list, so its rows can drop on them.
  const createDropTarget = createFolderDropTargets();
  const rootDropTarget = createDropTarget?.(() => null);

  const [folderSearch, setFolderSearch] = createSignal('');

  const [searchingFolders, setSearchingFolders] = createSignal(false);

  const tree = createMemo(() => buildFolderTree(sidebar.folders()));

  const filteredTree = createMemo(() =>
    filterFolderTree(tree(), folderSearch())
  );

  const selectedFolder = () => {
    const location = state.value().location;

    return location.kind === 'folder' ? location.id : undefined;
  };

  const selectFolder = (id: string | null) => {
    state.selectFolder(id);
    props.onNavigate?.();
  };

  return (
    <>
      <ViewSidebar.Section
        id="views"
        label={t('viewMenus.driveViews')}
        headerless
      >
        <DriveNavigation
          locationMenu={DriveLocationMenu}
          location={state.value().location}
          onNavigate={(tab) => {
            state.selectTab(tab);
            props.onNavigate?.();
          }}
        />
      </ViewSidebar.Section>
      <Show when={sidebar.favorites().length > 0}>
        <CollapsibleSection.Root
          sectionId="favorites"
          sectionLabel={t('drive.favorites')}
          open={state.value().favoritesOpen}
          onOpenChange={state.setFavoritesOpen}
        >
          <CollapsibleSection.Header>
            <CollapsibleSection.Trigger>
              <span class="min-w-0 truncate">{t('drive.favorites')}</span>
              <CollapsibleSection.Indicator />
            </CollapsibleSection.Trigger>
          </CollapsibleSection.Header>
          <CollapsibleSection.Content>
            <ViewSidebar.Nav aria-label={t('drive.favoritesNavLabel')}>
              <For each={sidebar.favorites()}>
                {(favorite) => (
                  <DriveFavorite
                    favorite={favorite}
                    onNavigate={props.onNavigate}
                  />
                )}
              </For>
            </ViewSidebar.Nav>
          </CollapsibleSection.Content>
        </CollapsibleSection.Root>
      </Show>
      <Show when={sidebar.databases().length > 0 || sidebar.databasesError()}>
        <CollapsibleSection.Root
          sectionId="databases"
          sectionLabel={t('drive.databases')}
          open={state.value().databasesOpen}
          onOpenChange={state.setDatabasesOpen}
        >
          <CollapsibleSection.Header>
            <CollapsibleSection.Trigger>
              <span class="min-w-0 truncate">{t('drive.databases')}</span>
              <CollapsibleSection.Indicator />
            </CollapsibleSection.Trigger>
          </CollapsibleSection.Header>
          <CollapsibleSection.Content>
            <DriveDatabases onNavigate={props.onNavigate} />
          </CollapsibleSection.Content>
        </CollapsibleSection.Root>
      </Show>
      <CollapsibleSection.Root
        sectionId="folders"
        sectionLabel={t('drive.folders')}
        open={state.value().rootOpen}
        onOpenChange={state.setRootOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span class="min-w-0 truncate">{t('drive.folders')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <CollapsibleSection.Action
            aria-label={t('drive.searchFolders')}
            onClick={() => {
              const open = !searchingFolders();

              setSearchingFolders(open);
              setFolderSearch('');

              if (open) state.setRootOpen(true);
            }}
          >
            <SearchIcon class="size-3.5" />
          </CollapsibleSection.Action>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <Show when={searchingFolders()}>
            <SearchBar
              label={t('drive.searchFolders')}
              placeholder={t('drive.searchFolders')}
              value={folderSearch()}
              onValueChange={setFolderSearch}
              class="mb-2"
            />
          </Show>
          <ViewSidebar.Nav aria-label={t('drive.folders')}>
            <DriveLocationMenu location={{ kind: 'folder', id: null }}>
              <div
                ref={(element) => rootDropTarget?.ref(element)}
                class={cn(
                  'rounded-lg',
                  rootDropTarget?.isOver() &&
                    'outline-2 -outline-offset-2 outline-accent'
                )}
              >
                <ViewSidebar.Item
                  active={selectedFolder() === null}
                  onClick={() => selectFolder(null)}
                >
                  <ViewSidebar.Icon>
                    <FolderIcon class="size-4" />
                  </ViewSidebar.Icon>
                  <span>{t('drive.driveRoot')}</span>
                </ViewSidebar.Item>
              </div>
            </DriveLocationMenu>
            <ViewSidebar.Branch>
              <Show
                when={!sidebar.foldersLoading()}
                fallback={
                  <Skeleton.List
                    label={t('drive.loadingFolders')}
                    variant="nav"
                    count={4}
                  />
                }
              >
                <Show
                  when={!sidebar.foldersError()}
                  fallback={
                    <div class="p-3 text-sm text-ink-muted">
                      {t('drive.foldersLoadFailed')}
                      <Button
                        variant="ghost"
                        onClick={() =>
                          fireAndForget(sidebar.retryFolders(), 'drive-view')
                        }
                      >
                        {t('drive.tryAgain')}
                      </Button>
                    </div>
                  }
                >
                  <FolderTree
                    locationMenu={DriveLocationMenu}
                    nodes={filteredTree()}
                    selectedId={selectedFolder()}
                    expandedIds={state.value().expandedFolderIds}
                    searching={!!folderSearch().trim()}
                    onToggle={state.toggleFolder}
                    onSelect={selectFolder}
                    createDropTarget={createDropTarget}
                  />
                  <Show when={filteredTree().length === 0}>
                    <p class="px-3 py-2 text-sm text-ink-extra-muted">
                      {folderSearch()
                        ? t('drive.folderSearchEmptyTitle')
                        : t('drive.folderSearchNoFoldersTitle')}
                    </p>
                  </Show>
                </Show>
              </Show>
            </ViewSidebar.Branch>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </>
  );
}

/** The import card, offering local uploads beside connected apps. */
function DriveImportPromotion() {
  const { actions } = useDriveView();
  return (
    <ConnectorImportSidebar
      category="files"
      class="mt-auto"
      alternatives={[
        {
          icon: UploadIcon,
          get label() {
            return t('drive.uploadFiles');
          },
          get description() {
            return t('drive.uploadFilesDescription');
          },
          onSelect: actions.uploadFiles,
        },
        {
          icon: FolderIcon,
          get label() {
            return t('drive.uploadAFolder');
          },
          get description() {
            return t('drive.uploadFolderDescription');
          },
          onSelect: actions.uploadFolder,
        },
      ]}
    />
  );
}

/**
 * Drive's tutorials: Docs, and Spreadsheets and Databases where they're
 * rolled out. Drive's own video is its list's row. Among several, each item
 * names its block.
 */
function DriveTutorials() {
  const { tutorials } = useDriveView();
  return (
    <ViewSidebar.Nav
      aria-label={t('tutorials.watchTutorial')}
      class="empty:hidden"
    >
      <For each={tutorials()}>
        {(id) => (
          <TutorialSidebarItem tutorial={id} named={tutorials().length > 1} />
        )}
      </For>
    </ViewSidebar.Nav>
  );
}

export function DriveSidebar() {
  const [content, setContent] = createSignal<HTMLDivElement>();
  // A long folder tree scrolls under a drag held at its edge.
  const drag = useDragDropContext();
  if (drag) {
    const [state] = drag;
    createDragAutoScroll({
      getViewport: () => {
        // The shared section controller already scrolls this viewport for headings.
        if (state.active.draggable?.data.dragType === SIDEBAR_SECTION_DRAG_TYPE)
          return;
        return content();
      },
      axis: 'both',
    });
  }
  return (
    <ViewSidebar.Root
      reorderId="drive"
      aria-label={t('drive.driveNavigationLabel')}
    >
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton />
          <ViewSidebar.Title>{t('drive.driveRoot')}</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <ViewSidebar.Primary>
        <DriveCreateMenu />
      </ViewSidebar.Primary>
      <ViewSidebar.Content ref={setContent}>
        <SidebarRoutineSuggestions surface="files" />
        <DriveTutorials />
        <DriveSidebarContent />
        <DriveImportPromotion />
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}
