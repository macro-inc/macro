import { createDragAutoScroll } from '@app/components/drag-drop/create-drag-auto-scroll';
import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { SIDEBAR_SECTION_DRAG_TYPE } from '@app/components/view-shell/core/section-order';
import { ConnectorImportSidebar } from '@app/features/connector-import/connector-import';
import { FavoriteContextMenu } from '@app/features/favorites/FavoriteContextMenu';
import { FavoriteIcon } from '@app/features/favorites/FavoriteIcon';
import {
  type CreateFolderDropTarget,
  createFolderDropTargets,
} from '@app/features/next-soup/actions';
import { SidebarRoutineSuggestions } from '@app/features/routine-suggestions/routine-suggestions';
import { TutorialSidebarItem } from '@app/features/video-tutorials';
import { t } from '@app/lib/i18n';
import { useFavoriteDisplayName } from '@app/util/favorites';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { isEntityDragData } from '@entity';
import { UnreadIndicator } from '@entity/components/UnreadIndicator';
import ClockIcon from '@icon/system/regular/clock.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import FolderSimpleUserIcon from '@icon/system/regular/folder-simple-user.svg';
import HardDrivesIcon from '@icon/system/regular/hard-drives.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import XIcon from '@icon/system/regular/x.svg';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { Key } from '@solid-primitives/keyed';
import { createDroppable, useDragDropContext } from '@thisbeyond/solid-dnd';
import { Button, cn, EmptyStatePanel, Tooltip } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  onCleanup,
  type ParentProps,
  Show,
} from 'solid-js';
import { InlineNameInput } from '../../components/redesign/inline-name-input';
import { RedesignFolderTree } from '../../components/redesign/redesign-folder-tree';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import type { DriveFolderMetadata } from '../../context/drive-source';
import {
  countDirectSubfolders,
  splitOwnedAndSharedFolders,
} from '../../core/drive-items';
import { buildFolderTree, type FlatFolderResult } from '../../core/folder-tree';
import type { DriveTab } from '../../core/types';
import { DriveLocationMenu } from '../../drive-location-menu';
import { DriveRedesignCreateMenu } from '../../drive-redesign-create-menu';
import {
  createDriveFolderSearch,
  searchFoldersFlat,
} from '../../primitives/drive-folder-search';
import { folderToProjectEntity } from '../shared/use-drive-display-items';

function DriveSidebarFavorite(props: {
  favorite: Favorite;
  unread: boolean;
  onNavigate?: () => void;
}) {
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
        <Show when={props.unread}>
          <UnreadIndicator active class="ml-auto" />
        </Show>
      </ViewSidebar.Item>
    </FavoriteContextMenu>
  );
}

/** The starred rows, with one unread read for all of them. */
function DriveSidebarFavorites(props: { onNavigate?: () => void }) {
  const { sidebar } = useDriveView();
  const unread = useDriveRedesign().createFavoritesUnread(sidebar.favorites);

  return (
    <ViewSidebar.Nav aria-label={t('drive.favorites')}>
      <For each={sidebar.favorites()}>
        {(favorite) => (
          <DriveSidebarFavorite
            favorite={favorite}
            unread={unread(favorite)}
            onNavigate={props.onNavigate}
          />
        )}
      </For>
    </ViewSidebar.Nav>
  );
}

function TrashNavDropItem(props: { active: boolean; onClick: () => void }) {
  const { host } = useDriveRedesign();
  const dragContext = useDragDropContext();
  const droppableId = `drive-sidebar-trash-drop-${createUniqueId()}`;

  const trashableEntities = (data: unknown) => {
    if (!isEntityDragData(data) || data.operation() !== 'move') return [];
    const dragged = data.selection?.entities() ?? [data];
    return dragged.filter(
      (entity) =>
        host.canMutateEntity(entity) &&
        !(entity.type === 'project' && entity.initiativeId)
    );
  };

  const droppable = dragContext
    ? createDroppable(droppableId, {
        isDropTargetDisabled: () =>
          trashableEntities(dragContext[0].active.draggable?.data).length === 0,
      })
    : undefined;

  if (dragContext) {
    const [, { onDragEnd }] = dragContext;
    onDragEnd(({ draggable, droppable: target }) => {
      if (target?.id !== droppableId) return;
      const data = draggable.data;
      const trashable = trashableEntities(data);
      if (trashable.length === 0) return;
      if (isEntityDragData(data)) data.selection?.clear();
      fireAndForget(
        host.trashEntitiesWithUndo(trashable),
        'drive-sidebar-trash-drop'
      );
    });
  }

  const isDragOverTrash = () => {
    if (!droppable?.isActiveDroppable || !dragContext) return false;
    return trashableEntities(dragContext[0].active.draggable?.data).length > 0;
  };

  return (
    <DriveLocationMenu location={{ kind: 'tab', tab: 'trash' }}>
      <div
        ref={(el) => droppable?.ref(el)}
        class={cn(
          'rounded-lg transition-colors',
          isDragOverTrash() &&
            'bg-failure/10 outline-2 -outline-offset-2 outline-failure-ink'
        )}
      >
        <ViewSidebar.Item active={props.active} onClick={props.onClick}>
          <ViewSidebar.Icon>
            <TrashIcon class="size-4 shrink-0" aria-hidden="true" />
          </ViewSidebar.Icon>
          <span class="truncate">{t('drive.trash')}</span>
        </ViewSidebar.Item>
      </div>
    </DriveLocationMenu>
  );
}

/** Inline folder rename and create, in the tree and in the search results. */
function createSidebarFolderEdits() {
  const { state, sidebar } = useDriveView();
  const { inlineEdit, host } = useDriveRedesign();

  const foldersById = createMemo(() => {
    const map = new Map<string, DriveFolderMetadata>();
    for (const folder of sidebar.folders()) map.set(folder.id, folder);
    return map;
  });

  const expandFolder = (id: string) => {
    if (!state.value().expandedFolderIds.includes(id)) {
      state.toggleFolder(id);
    }
  };

  return {
    foldersById,
    expandFolder,
    renamingId: () => {
      const target = inlineEdit.renaming();
      return target?.surface === 'sidebar' ? target.id : undefined;
    },
    creatingParentId: () => {
      const target = inlineEdit.creatingFolder();
      return target?.surface === 'sidebar' ? target.parentId : undefined;
    },
    commitRename: async (id: string, nextName: string) => {
      const folder = foldersById().get(id);
      if (!folder) {
        inlineEdit.cancelRename();
        return;
      }
      await inlineEdit.runCommit(() =>
        host.renameEntityInline(folderToProjectEntity(folder), nextName)
      );
    },
    commitCreate: async (parentId: string | null, name: string) => {
      await inlineEdit.runCommit(async () => {
        if (parentId) expandFolder(parentId);
        return (await host.createFolderInline(name, parentId)) !== undefined;
      });
    },
  };
}

/** The folder list once it has loaded, or why it has not. */
function FoldersLoadGate(props: ParentProps) {
  const { sidebar } = useDriveView();
  return (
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
          <div class="flex flex-col items-start gap-1.5 p-3 text-xs text-ink-muted">
            <span>{t('drive.loadFailed')}</span>
            <Button
              variant="ghost"
              size="xs"
              onClick={() =>
                fireAndForget(sidebar.retryFolders(), 'drive-redesign')
              }
            >
              {t('drive.tryAgain')}
            </Button>
          </div>
        }
      >
        {props.children}
      </Show>
    </Show>
  );
}

function DriveRedesignSidebarContent(props: {
  sharedFoldersOpen: boolean;
  onSharedFoldersOpenChange: (open: boolean) => void;
  onNavigate?: () => void;
}) {
  const { state, sidebar, actions } = useDriveView();
  const { inlineEdit, host } = useDriveRedesign();
  const panel = useSplitPanel();
  const edits = createSidebarFolderEdits();

  const createDropTarget = createFolderDropTargets({
    onMove: host.moveEntitiesWithUndo,
  });
  const rootDropTarget = createDropTarget?.(() => null);

  const subfolderCounts = createMemo(() =>
    countDirectSubfolders(sidebar.folders())
  );

  const split = createMemo(() =>
    splitOwnedAndSharedFolders(sidebar.folders(), actions.userId())
  );

  const ownedTree = createMemo(() => buildFolderTree(split().owned));
  const sharedTree = createMemo(() => buildFolderTree(split().shared));

  const selectedFolder = () => {
    const loc = state.value().location;
    return loc.kind === 'folder' ? loc.id : undefined;
  };

  const isTabActive = (tab: DriveTab) => {
    const loc = state.value().location;
    if (tab === 'owned' && loc.kind === 'folder' && loc.id === null) {
      return true;
    }
    return loc.kind === 'tab' && loc.tab === tab;
  };

  const navigateTab = (tab: DriveTab) => {
    state.selectTab(tab);
    props.onNavigate?.();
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
        <ViewSidebar.Nav aria-label={t('viewMenus.driveViews')}>
          <DriveLocationMenu location={{ kind: 'tab', tab: 'owned' }}>
            <div
              ref={(el) => rootDropTarget?.ref(el)}
              class={cn(
                'rounded-lg transition-colors',
                rootDropTarget?.isOver() &&
                  'bg-accent/12 outline-2 -outline-offset-2 outline-accent'
              )}
            >
              <ViewSidebar.Item
                active={isTabActive('owned')}
                onClick={() => navigateTab('owned')}
              >
                <ViewSidebar.Icon>
                  <HardDrivesIcon class="size-4 shrink-0" aria-hidden="true" />
                </ViewSidebar.Icon>
                <span class="truncate">{t('drive.myDrive')}</span>
              </ViewSidebar.Item>
            </div>
          </DriveLocationMenu>

          <DriveLocationMenu location={{ kind: 'tab', tab: 'recent' }}>
            <ViewSidebar.Item
              active={isTabActive('recent')}
              onClick={() => navigateTab('recent')}
            >
              <ViewSidebar.Icon>
                <ClockIcon class="size-4 shrink-0" aria-hidden="true" />
              </ViewSidebar.Icon>
              <span class="truncate">{t('drive.recent')}</span>
            </ViewSidebar.Item>
          </DriveLocationMenu>

          <DriveLocationMenu location={{ kind: 'tab', tab: 'shared' }}>
            <ViewSidebar.Item
              active={isTabActive('shared')}
              onClick={() => navigateTab('shared')}
            >
              <ViewSidebar.Icon>
                <UsersIcon class="size-4 shrink-0" aria-hidden="true" />
              </ViewSidebar.Icon>
              <span class="truncate">{t('drive.sharedWithMe')}</span>
            </ViewSidebar.Item>
          </DriveLocationMenu>

          <DriveLocationMenu location={{ kind: 'tab', tab: 'starred' }}>
            <ViewSidebar.Item
              active={isTabActive('starred')}
              onClick={() => navigateTab('starred')}
            >
              <ViewSidebar.Icon>
                <StarIcon class="size-4 shrink-0" aria-hidden="true" />
              </ViewSidebar.Icon>
              <span class="min-w-0 flex-1 truncate">{t('drive.starred')}</span>
              <Show when={sidebar.favorites().length > 0}>
                <span class="shrink-0 text-[11px] tabular-nums text-ink-subtle">
                  {sidebar.favorites().length}
                </span>
              </Show>
            </ViewSidebar.Item>
          </DriveLocationMenu>

          <TrashNavDropItem
            active={isTabActive('trash')}
            onClick={() => navigateTab('trash')}
          />
        </ViewSidebar.Nav>
      </ViewSidebar.Section>

      <CollapsibleSection.Root
        sectionId="folders"
        sectionLabel={t('drive.myFolders')}
        open={state.value().rootOpen}
        onOpenChange={state.setRootOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span class="min-w-0 truncate">{t('drive.myFolders')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <CollapsibleSection.Action
            aria-label={t('drive.newFolderInline')}
            onClick={() => {
              state.setRootOpen(true);
              inlineEdit.startCreateFolder({
                parentId: null,
                surface: 'sidebar',
              });
            }}
          >
            <FolderPlusIcon class="size-3.5" />
          </CollapsibleSection.Action>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label={t('drive.myFolders')}>
            <Show when={edits.creatingParentId() === null}>
              {/* The new folder's own row stands in while its name is written. */}
              <div
                class={cn(
                  'mb-0.5 flex h-(--sidebar-row-height) items-center gap-1.5 px-2',
                  inlineEdit.isPending() && 'hidden'
                )}
              >
                <FolderIcon class="size-4 shrink-0 text-accent" />
                <InlineNameInput
                  initialValue=""
                  isFolder
                  placeholder={t('drive.folderNamePlaceholder')}
                  ariaLabel={t('drive.newFolderInputLabel')}
                  disabled={inlineEdit.isPending()}
                  onCommit={(name) => edits.commitCreate(null, name)}
                  onCancel={inlineEdit.cancelCreateFolder}
                />
              </div>
            </Show>
            <FoldersLoadGate>
              <RedesignFolderTree
                nodes={ownedTree()}
                foldersById={edits.foldersById()}
                subfolderCounts={subfolderCounts()}
                selectedId={selectedFolder()}
                expandedIds={state.value().expandedFolderIds}
                searching={false}
                userId={actions.userId()}
                splitId={panel?.handle.id}
                locationMenu={DriveLocationMenu}
                createDropTarget={createDropTarget}
                renamingId={edits.renamingId()}
                creatingParentId={edits.creatingParentId()}
                inlinePending={inlineEdit.isPending()}
                onToggle={state.toggleFolder}
                onExpand={edits.expandFolder}
                onSelect={selectFolder}
                onStartCreateSubfolder={(parentId) =>
                  inlineEdit.startCreateFolder({
                    parentId,
                    surface: 'sidebar',
                  })
                }
                onCommitRename={edits.commitRename}
                onCancelRename={inlineEdit.cancelRename}
                onCommitCreateFolder={edits.commitCreate}
                onCancelCreateFolder={inlineEdit.cancelCreateFolder}
              />
              <Show
                when={
                  ownedTree().length === 0 && edits.creatingParentId() !== null
                }
              >
                <p class="px-3 py-1.5 text-xs text-ink-subtle">
                  {t('drive.emptyFolderTitle')}
                </p>
              </Show>
            </FoldersLoadGate>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>

      <Show when={split().shared.length > 0}>
        <CollapsibleSection.Root
          sectionId="shared-folders"
          sectionLabel={t('drive.sharedFolders')}
          open={props.sharedFoldersOpen}
          onOpenChange={props.onSharedFoldersOpenChange}
        >
          <CollapsibleSection.Header>
            <CollapsibleSection.Trigger>
              <span class="min-w-0 truncate">{t('drive.sharedFolders')}</span>
              <CollapsibleSection.Indicator />
            </CollapsibleSection.Trigger>
          </CollapsibleSection.Header>
          <CollapsibleSection.Content>
            <ViewSidebar.Nav aria-label={t('drive.sharedFolders')}>
              <RedesignFolderTree
                nodes={sharedTree()}
                foldersById={edits.foldersById()}
                subfolderCounts={subfolderCounts()}
                selectedId={selectedFolder()}
                expandedIds={state.value().expandedFolderIds}
                searching={false}
                sharedSection
                userId={actions.userId()}
                splitId={panel?.handle.id}
                locationMenu={DriveLocationMenu}
                createDropTarget={createDropTarget}
                renamingId={edits.renamingId()}
                inlinePending={inlineEdit.isPending()}
                onToggle={state.toggleFolder}
                onExpand={edits.expandFolder}
                onSelect={selectFolder}
                onCommitRename={edits.commitRename}
                onCancelRename={inlineEdit.cancelRename}
                onCommitCreateFolder={edits.commitCreate}
                onCancelCreateFolder={inlineEdit.cancelCreateFolder}
              />
            </ViewSidebar.Nav>
          </CollapsibleSection.Content>
        </CollapsibleSection.Root>
      </Show>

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
            <DriveSidebarFavorites onNavigate={props.onNavigate} />
          </CollapsibleSection.Content>
        </CollapsibleSection.Root>
      </Show>
    </>
  );
}

function DriveImportPromotion() {
  const { actions } = useDriveView();
  return (
    <ConnectorImportSidebar
      category="files"
      class="mt-auto"
      alternatives={[
        {
          icon: UploadIcon,
          label: t('drive.uploadFiles'),
          description: t('create.guideUploadFiles'),
          onSelect: actions.uploadFiles,
        },
        {
          icon: FolderIcon,
          label: t('drive.uploadFolder'),
          description: t('create.guideUploadFolder'),
          onSelect: actions.uploadFolder,
        },
      ]}
    />
  );
}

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

// Orders an owned folder ahead of a shared one only within a name-match group.
const OWNED_SEARCH_BOOST = 0.2;

function FolderSearchRow(props: {
  row: FlatFolderResult<DriveFolderMetadata>;
  shared: boolean;
  active: boolean;
  edits: ReturnType<typeof createSidebarFolderEdits>;
  createDropTarget: CreateFolderDropTarget | undefined;
  onSelect: (id: string) => void;
  /** Where focus last sat in the results, kept while a row's menu has it. */
  lastFocus: () => Element | undefined;
  /** Takes focus when this row has left the results. */
  onFocusLost: () => void;
}) {
  const { inlineEdit, userName } = useDriveRedesign();
  const folder = () => props.row.folder;
  const dropTarget = props.createDropTarget?.(() => folder().id);
  // Only folders that share a name show where they are, so rows stay short.
  const path = () =>
    props.row.ancestors.map((parent) => parent.name).join(' / ');
  const fullPath = () =>
    [...props.row.ancestors, folder()].map((item) => item.name).join(' / ');
  // A same-name folder with no parent to show says whose it is instead.
  const location = () => {
    if (!props.row.sharesName) return undefined;
    if (path()) return path();
    if (!props.shared) return t('drive.myFolders');
    return userName(folder().userId) || t('drive.sharedFolders');
  };
  const tooltip = () => {
    const owner = location();
    if (!owner || path()) return fullPath();
    return t('drive.folderSearchRowTooltip', {
      name: folder().name,
      location: owner,
    });
  };
  let label: HTMLSpanElement | undefined;
  let rowBox: HTMLDivElement | undefined;
  let rowButton: HTMLButtonElement | undefined;
  // An inline field that closes takes focus with it: give it back to the
  // row so the arrow keys keep working, unless focus has gone elsewhere.
  const refocusRow = () =>
    queueMicrotask(() => {
      const active = document.activeElement;
      if (active && active !== document.body) return;
      if (rowButton?.isConnected) rowButton.focus();
    });
  // The results drop a row as soon as it stops matching or goes to Trash,
  // focused field or open menu and all: leave focus in the list so its keys,
  // Escape included, keep working. A field disabled while its save is
  // pending, or a closed menu, has already let focus fall to the page.
  const lastFocus = props.lastFocus;
  const onFocusLost = props.onFocusLost;
  onCleanup(() => {
    const active = document.activeElement;
    const inRow = (node: Element | null | undefined) =>
      Boolean(node && rowBox?.contains(node));
    const held =
      !active || active === document.body
        ? Boolean(rowBox?.querySelector('input')) || inRow(lastFocus())
        : inRow(active);
    if (!held) return;
    queueMicrotask(() => {
      const now = document.activeElement;
      if (!now || now === document.body) onFocusLost();
    });
  });

  return (
    <div ref={rowBox} class="contents">
      <Show
        when={props.edits.renamingId() === folder().id}
        fallback={
          <DriveLocationMenu location={{ kind: 'folder', id: folder().id }}>
            <div
              ref={(element) => dropTarget?.ref(element)}
              class={cn(
                'rounded-lg transition-colors',
                dropTarget?.isOver() &&
                  'bg-accent/12 outline-2 -outline-offset-2 outline-accent'
              )}
            >
              {/* The row is the tooltip's trigger, so keyboard focus shows it
                  too. A nested folder's path shows nowhere else; any other
                  tooltip only repeats a cut-off label. */}
              <Tooltip.Root
                measureTarget={
                  props.row.sharesName || !path() ? () => label : undefined
                }
              >
                <Tooltip.Trigger
                  as={ViewSidebar.Item}
                  ref={rowButton}
                  active={props.active}
                  // The app hides focus outlines; mark the keyboard row as
                  // Chat's search results do.
                  class={cn(
                    !props.active &&
                      'focus-visible:bg-hover focus-visible:text-ink'
                  )}
                  onClick={() => props.onSelect(folder().id)}
                  data-folder-search-row=""
                >
                  <ViewSidebar.Icon>
                    <Show
                      when={props.shared}
                      fallback={<FolderIcon class="size-4" />}
                    >
                      <FolderSimpleUserIcon class="size-4" />
                    </Show>
                  </ViewSidebar.Icon>
                  <span ref={label} class="block min-w-0 flex-1 truncate">
                    {folder().name}
                    <Show when={location()}>
                      {(text) => (
                        <span class="ml-1.5 text-xs text-ink-subtle">
                          {text()}
                        </span>
                      )}
                    </Show>
                  </span>
                </Tooltip.Trigger>
                <Tooltip.Portal>
                  <Tooltip.Content>
                    <div class="text-xs">{tooltip()}</div>
                  </Tooltip.Content>
                </Tooltip.Portal>
              </Tooltip.Root>
            </div>
          </DriveLocationMenu>
        }
      >
        <div class="flex h-(--sidebar-row-height) items-center gap-1.5 px-2">
          <FolderIcon class="size-4 shrink-0 text-ink-muted" />
          <InlineNameInput
            initialValue={folder().name}
            isFolder
            ariaLabel={t('drive.renameInputLabel', { name: folder().name })}
            disabled={inlineEdit.isPending()}
            onCommit={async (nextName) => {
              await props.edits.commitRename(folder().id, nextName);
              refocusRow();
            }}
            onCancel={() => {
              inlineEdit.cancelRename();
              refocusRow();
            }}
          />
        </div>
      </Show>
      <Show when={props.edits.creatingParentId() === folder().id}>
        {/* A subfolder started from a result is named under its row; it
            joins the results once it is saved. */}
        <ViewSidebar.Branch>
          <div class="flex h-(--sidebar-row-height) items-center gap-1.5 px-2">
            <FolderIcon class="size-4 shrink-0 text-accent" />
            <InlineNameInput
              initialValue=""
              isFolder
              placeholder={t('drive.folderNamePlaceholder')}
              ariaLabel={t('drive.newFolderInputLabel')}
              disabled={inlineEdit.isPending()}
              onCommit={async (name) => {
                await props.edits.commitCreate(folder().id, name);
                refocusRow();
              }}
              onCancel={() => {
                inlineEdit.cancelCreateFolder();
                refocusRow();
              }}
            />
          </div>
        </ViewSidebar.Branch>
      </Show>
    </div>
  );
}

/**
 * Every folder the viewer can open, owned and shared, as one flat list in
 * place of the sidebar while its search is open. Arrow keys move between
 * rows; Escape closes the search.
 */
function DriveFolderSearchResults(props: {
  query: string;
  results: FlatFolderResult<DriveFolderMetadata>[];
  ref: (element: HTMLDivElement) => void;
  onRowFocus: (row: HTMLElement) => void;
  onClearQuery: () => void;
  onLeaveTop: () => void;
  onClose: () => void;
}) {
  const { state, actions } = useDriveView();
  const { host } = useDriveRedesign();
  const edits = createSidebarFolderEdits();
  const createDropTarget = createFolderDropTargets({
    onMove: host.moveEntitiesWithUndo,
  });
  let list: HTMLDivElement | undefined;
  // Where focus last sat in the results, kept while a menu opened from a row
  // has it, so a row that leaves can tell it held focus.
  let lastFocus: Element | undefined;

  const isShared = (folder: DriveFolderMetadata) => {
    const userId = actions.userId();
    return Boolean(userId) && folder.userId !== userId;
  };
  const selectedFolder = () => {
    const loc = state.value().location;
    return loc.kind === 'folder' ? loc.id : undefined;
  };

  const rows = () => [
    ...(list?.querySelectorAll<HTMLElement>('[data-folder-search-row]') ?? []),
  ];
  const focusList = () => (rows()[0] ?? list)?.focus();
  const onKeyDown = (event: KeyboardEvent) => {
    const target = event.target;
    if (!(target instanceof HTMLElement)) return;
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey)
      return;
    // A menu opened from a row is elsewhere in the DOM: its keys are its own.
    if (!list?.contains(target)) return;
    const onRow = target.matches('[data-folder-search-row]');
    if (event.key === 'Escape') {
      // An inline name field cancels itself.
      if (target instanceof HTMLInputElement) return;
      event.preventDefault();
      event.stopPropagation();
      props.onClose();
      return;
    }
    if (!onRow) return;

    const all = rows();
    const index = all.indexOf(target);
    let next: HTMLElement | undefined;
    if (event.key === 'ArrowDown') next = all[index + 1];
    else if (event.key === 'ArrowUp') {
      if (index === 0) {
        event.preventDefault();
        props.onLeaveTop();
        return;
      }
      next = all[index - 1];
    } else if (event.key === 'Home') next = all[0];
    else if (event.key === 'End') next = all.at(-1);
    else return;

    event.preventDefault();
    next?.focus();
  };

  return (
    <div
      ref={(element) => {
        list = element;
        props.ref(element);
      }}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      // A row's menu is portaled, but its focus events still reach here.
      onFocusIn={(event) => {
        const target = event.target;
        if (!(target instanceof HTMLElement) || !list?.contains(target)) return;
        lastFocus = target;
        if (target.matches('[data-folder-search-row]'))
          props.onRowFocus(target);
      }}
      onFocusOut={(event) => {
        if (!(event.target instanceof Node) || !list?.contains(event.target))
          return;
        const next = event.relatedTarget;
        const kept =
          next instanceof Element &&
          (list?.contains(next) || next.closest('[role="menu"]'));
        if (!kept) lastFocus = undefined;
      }}
      class="flex min-w-0 grow flex-col outline-none"
    >
      <FoldersLoadGate>
        <Show
          when={props.results.length > 0}
          fallback={
            <EmptyStatePanel
              centered
              graphic={EmptyStateNoSearchMatchGraphic}
              title={
                props.query.trim()
                  ? t('drive.folderSearchEmptyTitle')
                  : t('drive.folderSearchNoFoldersTitle')
              }
              description={
                <span class="[overflow-wrap:anywhere]">
                  {props.query.trim()
                    ? t('drive.folderSearchEmptyDescription', {
                        query: props.query.trim(),
                      })
                    : t('drive.folderSearchNoFoldersDescription')}
                </span>
              }
              primaryAction={
                props.query.trim()
                  ? {
                      label: t('drive.clearSearch'),
                      icon: XIcon,
                      onClick: props.onClearQuery,
                    }
                  : undefined
              }
            />
          }
        >
          <ViewSidebar.Nav aria-label={t('drive.folderSearchResults')}>
            <Key each={props.results} by={(row) => row.folder.id}>
              {(row) => (
                <FolderSearchRow
                  row={row()}
                  shared={isShared(row().folder)}
                  active={selectedFolder() === row().folder.id}
                  edits={edits}
                  createDropTarget={createDropTarget}
                  onSelect={state.selectFolder}
                  lastFocus={() => lastFocus}
                  onFocusLost={focusList}
                />
              )}
            </Key>
          </ViewSidebar.Nav>
        </Show>
      </FoldersLoadGate>
    </div>
  );
}

export function DriveRedesignSidebar(props: {
  onStartInlineFolder: () => void;
}) {
  const { sidebar, actions } = useDriveView();
  const [content, setContent] = createSignal<HTMLDivElement>();
  const drag = useDragDropContext();
  if (drag) {
    const [dragState] = drag;
    createDragAutoScroll({
      getViewport: () => {
        if (
          dragState.active.draggable?.data.dragType ===
          SIDEBAR_SECTION_DRAG_TYPE
        ) {
          return;
        }
        return content();
      },
      axis: 'both',
    });
  }

  // Lives here so the section keeps its state while search replaces it.
  const [sharedFoldersOpen, setSharedFoldersOpen] = createSignal(true);

  const folderSearch = createDriveFolderSearch();
  const results = createMemo(() => {
    if (!folderSearch.isOpen()) return [];
    const userId = actions.userId();
    return searchFoldersFlat(sidebar.folders(), folderSearch.query(), {
      boost: (folder) =>
        !userId || folder.userId === userId ? OWNED_SEARCH_BOOST : 0,
    });
  });

  let root: HTMLElement | undefined;
  let searchInput: HTMLInputElement | undefined;
  let resultList: HTMLDivElement | undefined;
  // The row the arrow keys last reached, so going back to the results
  // returns to it, as Chat's do. A new query starts from the top.
  let lastRow: HTMLElement | undefined;
  const searchButton = () =>
    [
      ...(root?.querySelectorAll<HTMLElement>(
        '[data-view-sidebar-header] [aria-expanded]'
      ) ?? []),
    ].find(
      (button) => button.getAttribute('aria-label') === t('drive.searchFolders')
    );

  // Focus inside the results goes back to the search button, not the page.
  const closeSearch = () => {
    const focusedResult = resultList?.contains(document.activeElement);
    folderSearch.close();
    if (focusedResult) queueMicrotask(() => searchButton()?.focus());
  };

  // Escape in the field has already blurred it, and goes back to the row the
  // keys left; ArrowDown and Enter start at the top, as in Chat.
  const focusResults = () => {
    const fromEscape = document.activeElement !== searchInput;
    if (fromEscape && lastRow?.isConnected && resultList?.contains(lastRow)) {
      lastRow.focus();
      return;
    }
    const first = resultList?.querySelector<HTMLElement>(
      '[data-folder-search-row]'
    );
    (first ?? resultList)?.focus();
  };

  return (
    <ViewSidebar.Root
      ref={root}
      reorderId="drive"
      aria-label={t('drive.driveNavigationLabel')}
    >
      <ViewSidebar.Header
        searchLabel={t('drive.searchFolders')}
        searchOpen={folderSearch.isOpen()}
        onSearchOpenChange={(open) =>
          open ? folderSearch.open() : closeSearch()
        }
        search={() => (
          <ViewSidebar.Search
            ref={(element) => {
              searchInput = element;
            }}
            label={t('drive.searchFolders')}
            value={folderSearch.query()}
            onValueChange={(query) => {
              lastRow = undefined;
              folderSearch.setQuery(query);
            }}
            focusResults={focusResults}
            hasResults={() => results().length > 0}
          />
        )}
      >
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton />
          <ViewSidebar.Title>{t('drive.driveRoot')}</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <ViewSidebar.Primary>
        <DriveRedesignCreateMenu
          presentation="sidebar"
          onStartInlineFolder={props.onStartInlineFolder}
        />
      </ViewSidebar.Primary>
      <ViewSidebar.Content ref={setContent}>
        <SidebarRoutineSuggestions surface="files" />
        <Show
          when={folderSearch.isOpen()}
          fallback={
            <>
              <DriveTutorials />
              <DriveRedesignSidebarContent
                sharedFoldersOpen={sharedFoldersOpen()}
                onSharedFoldersOpenChange={setSharedFoldersOpen}
              />
            </>
          }
        >
          <DriveFolderSearchResults
            ref={(element) => {
              resultList = element;
            }}
            query={folderSearch.query()}
            results={results()}
            onRowFocus={(row) => {
              lastRow = row;
            }}
            onClearQuery={() => {
              lastRow = undefined;
              folderSearch.setQuery('');
              searchInput?.focus();
            }}
            onLeaveTop={() => searchInput?.focus()}
            onClose={closeSearch}
          />
        </Show>
        <DriveImportPromotion />
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}
