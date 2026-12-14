import {
  useViewControlHotkeys,
  ViewSwitchTrigger,
} from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { createFolderDropTargets } from '@app/features/next-soup/actions';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { EntityIcon } from '@core/component/EntityIcon';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import { fireAndForget } from '@core/util/fireAndForget';
import ShareIcon from '@icon/share.svg';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import ColumnsIcon from '@icon/system/regular/columns.svg';
import DotsIcon from '@icon/system/regular/dots-three.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import ListIcon from '@icon/system/regular/list.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import SortAscIcon from '@icon/system/regular/sort-ascending.svg';
import SortDescIcon from '@icon/system/regular/sort-descending.svg';
import SquaresFourIcon from '@icon/system/regular/squares-four.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { Button, ButtonGroup, cn, Dropdown, Tabs } from '@ui';
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';
import {
  type RedesignBreadcrumbSegment,
  RedesignBreadcrumbs,
} from '../../components/redesign/redesign-breadcrumbs';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import { isOptimisticFolderId } from '../../core/drive-optimistic-folders';
import type { DriveRootBrowseMode } from '../../core/drive-view-mode';
import { folderAncestors } from '../../core/folder-tree';
import { DRIVE_SORT_OPTIONS, type DriveSort } from '../../core/types';
import { DriveRedesignCreateMenu } from '../../drive-redesign-create-menu';
import { driveTabTitle } from '../shared/drive-tab-title';
import {
  folderToProjectEntity,
  useDriveDisplayItems,
} from '../shared/use-drive-display-items';
import { DriveDesktopFilterBar } from './drive-filter-bar';

/** What the header gives up, in order, when its actions would overflow it. */
const HEADER_COLLAPSE_ORDER = [
  'shareLabel',
  'viewOptions',
  'rootTabs',
  'copyLink',
  'crumbs',
] as const;

export type DriveHeaderProjectMode = 'files' | 'tasks' | 'overview';
export function DriveRedesignHeader(props: {
  onStartInlineFolder: () => void;
  projectMode?: () => DriveHeaderProjectMode;
  onProjectModeChange?: (mode: DriveHeaderProjectMode) => void;
}) {
  const { state, sidebar, actions, projectFoldersEnabled } = useDriveView();
  const { preferences, inlineEdit, host, registerFocusSearch } =
    useDriveRedesign();
  const display = useDriveDisplayItems();
  const panel = useSplitPanelOrThrow();
  const createDropTarget = createFolderDropTargets({
    onMove: host.moveEntitiesWithUndo,
  });

  let focusSearchFn: (() => void) | undefined;
  let openFilterFn: (() => boolean) | undefined;
  // A narrow pane (the desktop window has no minimum width) drops Share's
  // label, then hides List, Grid and Sort, then the Browse and All files tabs,
  // then Copy Share Link (the folder's "…" menu keeps Copy Link: a folder's
  // Share dialog has no link card), then the middle breadcrumbs, rather than
  // push New, Search and Share past the header's edge. Each comes back once
  // there is room.
  const [headerActions, setHeaderActions] = createSignal<HTMLDivElement>();
  const collapsed = createLabelCollapse(
    headerActions,
    () => HEADER_COLLAPSE_ORDER,
    { watchContent: true }
  );

  onCleanup(
    registerFocusSearch(() => {
      focusSearchFn?.();
    })
  );

  const location = () => state.value().location;

  const isTrash = () => {
    const loc = location();
    return loc.kind === 'tab' && loc.tab === 'trash';
  };

  const isStarred = () => {
    const loc = location();
    return loc.kind === 'tab' && loc.tab === 'starred';
  };

  const isRecent = () => {
    const loc = location();
    return loc.kind === 'tab' && loc.tab === 'recent';
  };

  const activeViewMode = () => preferences.viewMode();

  const activeFolderId = () => state.projectId();

  const activeFolder = createMemo(() => {
    const id = activeFolderId();
    if (!id) return undefined;
    return sidebar.folders().find((folder) => folder.id === id);
  });

  const ancestors = createMemo(() => {
    const id = activeFolderId();
    if (!id) return [];
    return folderAncestors(sidebar.folders(), id);
  });

  // A folder still being created has no id the server knows to share.
  const shareableFolder = () => {
    const folder = activeFolder();
    return folder && !isOptimisticFolderId(folder.id) ? folder : undefined;
  };
  const shareOpenFolder = () => {
    const folder = shareableFolder();
    if (folder) host.shareEntities([folderToProjectEntity(folder)]);
  };

  const parentFolder = createMemo(() => {
    const chain = ancestors();
    if (chain.length <= 1) return undefined;
    return chain[chain.length - 2];
  });

  const breadcrumbSegments = createMemo<RedesignBreadcrumbSegment[]>(() => {
    const chain = ancestors();
    if (chain.length === 0) return [];
    const rootSegment: RedesignBreadcrumbSegment = {
      id: 'drive-root',
      label: t('drive.myDrive'),
      folderId: null,
      onSelect: () => state.selectTab('owned'),
    };
    return [
      rootSegment,
      ...chain.map((folder) => ({
        id: folder.id,
        label: folder.name,
        folderId: folder.id,
        onSelect: () => state.selectFolder(folder.id),
      })),
    ];
  });

  const viewTitle = () => {
    const loc = location();
    if (loc.kind === 'folder') return t('drive.myDrive');
    return driveTabTitle(loc.tab);
  };

  const searchPlaceholder = () => {
    const folder = activeFolder();
    if (folder)
      return t('drive.searchFolderPlaceholder', { name: folder.name });
    if (isTrash()) return t('drive.searchTrashPlaceholder');
    if (isStarred()) return t('drive.searchStarredPlaceholder');
    return t('drive.searchDrivePlaceholder');
  };

  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: () => panel.isPanelActive(),
    search: {
      description: t('drive.searchDrivePlaceholder'),
      run: () => {
        focusSearchFn?.();
        return true;
      },
    },
    filter: {
      description: t('drive.viewOptions'),
      run: () => {
        if (!showFilters()) return false;
        return openFilterFn?.() ?? false;
      },
    },
  });

  const activeProject = createMemo(() => {
    if (!projectFoldersEnabled?.()) return undefined;
    const folder = activeFolder();
    return folder?.initiativeId ? folder : undefined;
  });
  const currentProjectMode = (): DriveHeaderProjectMode =>
    activeProject() ? (props.projectMode?.() ?? 'files') : 'files';

  const showFilters = () =>
    !isTrash() && !isStarred() && currentProjectMode() === 'files';
  const showViewModeControls = () =>
    !isTrash() && currentProjectMode() === 'files';
  const showSortMenu = () =>
    !isTrash() &&
    !isRecent() &&
    !isStarred() &&
    currentProjectMode() === 'files';
  const showRootTabs = () =>
    display.isMyDriveRoot() && !display.isSearching() && !display.hasFilters();

  const currentSortDirectionIcon = () =>
    preferences.sortDirection() === 'asc' ? (
      <SortAscIcon class="size-4" aria-hidden="true" />
    ) : (
      <SortDescIcon class="size-4" aria-hidden="true" />
    );

  return (
    <>
      <ListHeader
        actionsRef={setHeaderActions}
        title={
          <div class="flex min-w-0 items-center gap-2.5">
            <Show
              when={activeFolder()}
              fallback={
                <>
                  <ViewSwitchTrigger
                    fallback={
                      <span class="truncate text-sm font-semibold tracking-[-0.02em] text-ink">
                        {viewTitle()}
                      </span>
                    }
                  >
                    {viewTitle()}
                  </ViewSwitchTrigger>
                  <Show when={showRootTabs()}>
                    <div
                      class={cn('contents', collapsed('rootTabs') && 'hidden')}
                    >
                      <Tabs<DriveRootBrowseMode>
                        aria-label={t('drive.rootModeLabel')}
                        size="md"
                        value={preferences.rootMode()}
                        onChange={preferences.setRootMode}
                        options={[
                          { value: 'browse', label: t('drive.browseMode') },
                          { value: 'all', label: t('drive.allFilesMode') },
                        ]}
                      />
                    </div>
                  </Show>
                </>
              }
            >
              {(folder) => {
                const folderEntity = () => folderToProjectEntity(folder());
                const canMutate = () => host.canMutateEntity(folderEntity());
                return (
                  <RedesignBreadcrumbs
                    segments={breadcrumbSegments()}
                    compact={collapsed('crumbs')}
                    createDropTarget={createDropTarget}
                    parentLabel={parentFolder()?.name ?? t('drive.myDrive')}
                    onNavigateUp={() => {
                      const parent = parentFolder();
                      if (parent) state.selectFolder(parent.id);
                      else state.selectTab('owned');
                    }}
                    trailingMenu={
                      <Dropdown placement="bottom-start">
                        <Dropdown.Trigger
                          as={Button}
                          variant="ghost"
                          size="icon-sm"
                          aria-label={t('drive.moreActions')}
                          tooltip={t('drive.moreActions')}
                        >
                          <DotsIcon class="size-4" aria-hidden="true" />
                        </Dropdown.Trigger>
                        <Dropdown.Content class="min-w-48">
                          <Show
                            when={
                              folder().initiativeId && host.openInProjects
                                ? folder().initiativeId
                                : undefined
                            }
                          >
                            {(initId) => (
                              <Dropdown.Item
                                onSelect={() => host.openInProjects?.(initId())}
                              >
                                <ArrowSquareOutIcon
                                  class="size-3.5 shrink-0"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.openInProjects')}</span>
                              </Dropdown.Item>
                            )}
                          </Show>
                          <Show when={canMutate()}>
                            <Dropdown.Item
                              onSelect={() => props.onStartInlineFolder()}
                            >
                              <FolderPlusIcon
                                class="size-3.5 shrink-0"
                                aria-hidden="true"
                              />
                              <span>{t('drive.newSubfolder')}</span>
                            </Dropdown.Item>
                            <Dropdown.Item
                              onSelect={() =>
                                inlineEdit.startRename({
                                  id: folder().id,
                                  name: folder().name,
                                  isFolder: true,
                                  surface: 'sidebar',
                                })
                              }
                            >
                              <PencilIcon
                                class="size-3.5 shrink-0"
                                aria-hidden="true"
                              />
                              <span>{t('drive.rename')}</span>
                            </Dropdown.Item>
                          </Show>
                          <Dropdown.Item
                            onSelect={() =>
                              host.shareEntities([folderEntity()])
                            }
                          >
                            <ShareIcon
                              class="size-3.5 shrink-0"
                              aria-hidden="true"
                            />
                            <span>{t('drive.share')}</span>
                          </Dropdown.Item>
                          <Dropdown.Item
                            onSelect={() =>
                              fireAndForget(
                                host.copyLink(folderEntity()),
                                'drive-header-copy-folder-link'
                              )
                            }
                          >
                            <LinkIcon
                              class="size-3.5 shrink-0"
                              aria-hidden="true"
                            />
                            <span>{t('entityActions.copyLink')}</span>
                          </Dropdown.Item>
                          <Show when={actions.canOpenNewSplit()}>
                            <Dropdown.Item
                              onSelect={() =>
                                host.openFolderInNewSplit(folderEntity())
                              }
                            >
                              <ColumnsIcon
                                class="size-3.5 shrink-0"
                                aria-hidden="true"
                              />
                              <span>{t('drive.openInNewSplit')}</span>
                            </Dropdown.Item>
                          </Show>
                          <Show
                            when={
                              folder().initiativeId && host.openInProjects
                                ? folder().initiativeId
                                : undefined
                            }
                          >
                            {(initId) => (
                              <Dropdown.Item
                                onSelect={() => host.openInProjects?.(initId())}
                              >
                                <ArrowSquareOutIcon
                                  class="size-3.5 shrink-0"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.openInProjects')}</span>
                              </Dropdown.Item>
                            )}
                          </Show>
                          <Show when={canMutate()}>
                            <Dropdown.Separator />
                            <Dropdown.Item
                              class="text-failure-ink data-highlighted:text-failure-ink"
                              onSelect={() => {
                                const initId = folder().initiativeId;
                                if (initId && host.deleteProject) {
                                  fireAndForget(
                                    host.deleteProject(initId, folder().name),
                                    'drive-header-delete-project'
                                  );
                                  return;
                                }
                                const parent = parentFolder();
                                const trashAndLeave = async () => {
                                  const ok = await host.trashEntitiesWithUndo([
                                    folderEntity(),
                                  ]);
                                  if (!ok) return;
                                  if (parent) state.selectFolder(parent.id);
                                  else state.selectTab('owned');
                                };
                                fireAndForget(
                                  trashAndLeave(),
                                  'drive-header-trash-folder'
                                );
                              }}
                            >
                              <TrashIcon
                                class="size-3.5 shrink-0"
                                aria-hidden="true"
                              />
                              <span>
                                {folder().initiativeId
                                  ? t('drive.deleteProject')
                                  : t('drive.moveToTrash')}
                              </span>
                            </Dropdown.Item>
                          </Show>
                        </Dropdown.Content>
                      </Dropdown>
                    }
                  />
                );
              }}
            </Show>
          </div>
        }
      >
        {/* A wrapper the header's row keeps, so hiding the group never adds or removes a child. */}
        <div class={cn('contents', collapsed('viewOptions') && 'hidden')}>
          <Show when={showViewModeControls()}>
            <HeaderActionGroup label={t('drive.viewModeLabel')} size="md">
              <ButtonGroup.Button
                size="icon-md"
                aria-label={t('drive.viewList')}
                tooltip={t('drive.viewList')}
                aria-pressed={activeViewMode() === 'list'}
                onClick={() => preferences.setViewMode('list')}
              >
                <ListIcon class="size-4" aria-hidden="true" />
              </ButtonGroup.Button>
              <ButtonGroup.Button
                size="icon-md"
                aria-label={t('drive.viewGrid')}
                tooltip={t('drive.viewGrid')}
                aria-pressed={activeViewMode() === 'grid'}
                onClick={() => preferences.setViewMode('grid')}
              >
                <SquaresFourIcon class="size-4" aria-hidden="true" />
              </ButtonGroup.Button>

              <Show when={showSortMenu()}>
                <Dropdown placement="bottom-end">
                  <Dropdown.Trigger
                    as={ButtonGroup.Button}
                    size="icon-md"
                    aria-label={t('drive.sortBy')}
                    tooltip={t('drive.sortBy')}
                  >
                    {currentSortDirectionIcon()}
                  </Dropdown.Trigger>
                  <Dropdown.Content class="min-w-48">
                    <Dropdown.Group>
                      <Dropdown.GroupLabel>
                        {t('drive.sortBy')}
                      </Dropdown.GroupLabel>
                      <Dropdown.RadioGroup
                        value={state.value().sort}
                        onChange={(value) => state.setSort(value as DriveSort)}
                      >
                        <For each={DRIVE_SORT_OPTIONS}>
                          {(option) => (
                            <Dropdown.RadioItem value={option.id} closeOnSelect>
                              <span class="flex-1">{option.label}</span>
                              <Dropdown.ItemIndicator>
                                <CheckIcon class="size-3.5 text-accent" />
                              </Dropdown.ItemIndicator>
                            </Dropdown.RadioItem>
                          )}
                        </For>
                      </Dropdown.RadioGroup>
                    </Dropdown.Group>
                    <Dropdown.Separator />
                    <Dropdown.Group>
                      <Dropdown.GroupLabel>
                        {t('drive.displayOptions')}
                      </Dropdown.GroupLabel>
                      <Dropdown.Item
                        onSelect={() => preferences.toggleSortDirection()}
                      >
                        <span class="flex-1">
                          {preferences.sortDirection() === 'asc'
                            ? t('drive.sortDirectionAsc')
                            : t('drive.sortDirectionDesc')}
                        </span>
                        {currentSortDirectionIcon()}
                      </Dropdown.Item>
                      <Dropdown.CheckboxItem
                        checked={preferences.foldersFirst()}
                        onChange={preferences.setFoldersFirst}
                      >
                        <span class="flex-1">{t('drive.foldersFirst')}</span>
                        <Dropdown.ItemIndicator>
                          <CheckIcon class="size-3.5 text-accent" />
                        </Dropdown.ItemIndicator>
                      </Dropdown.CheckboxItem>
                    </Dropdown.Group>
                  </Dropdown.Content>
                </Dropdown>
              </Show>
            </HeaderActionGroup>
          </Show>
        </div>

        <Show when={!isTrash()}>
          <DriveRedesignCreateMenu
            presentation="toolbar"
            onStartInlineFolder={props.onStartInlineFolder}
          />
        </Show>

        <ListHeaderSearch
          label={t('drive.searchDrivePlaceholder')}
          placeholder={searchPlaceholder()}
          value={state.value().search}
          focusResults={() => panel.panelRef()?.focus()}
          onValueChange={state.setSearch}
          registerFocus={(focus) => {
            focusSearchFn = focus;
          }}
        />

        {/* Keyed so copy feedback stays with its folder. No Cmd+S: a
            document open beside the list binds it in this pane. */}
        <Show when={shareableFolder()?.id} keyed>
          {(id) => (
            <div
              class="group/header-labels contents"
              data-labels-hidden={collapsed('shareLabel') ? '' : undefined}
            >
              <ShareTrigger
                size="md"
                id={id}
                blockType="project"
                showCopyLink={!collapsed('copyLink')}
                onClick={shareOpenFolder}
              />
            </div>
          )}
        </Show>
      </ListHeader>

      <Show when={activeProject()}>
        {(project) => (
          <div
            data-drive-project-bar=""
            class="flex shrink-0 items-center justify-between gap-3 border-b border-edge-muted bg-panel/40 px-4 py-1.5"
          >
            <div class="flex min-w-0 items-center gap-2.5">
              <div class="flex items-center gap-1.5 text-xs font-medium text-ink-muted">
                <EntityIcon
                  targetType="initiative"
                  appearance={project().appearance}
                  size="xs"
                />
                <span>{t('drive.kindProject')}</span>
              </div>
              <Show when={props.onProjectModeChange}>
                {(onChange) => (
                  <Tabs<DriveHeaderProjectMode>
                    aria-label={t('drive.projectModeLabel')}
                    size="sm"
                    value={currentProjectMode()}
                    onChange={onChange()}
                    options={[
                      { value: 'files', label: t('drive.projectModeFiles') },
                      { value: 'tasks', label: t('drive.projectModeTasks') },
                      {
                        value: 'overview',
                        label: t('drive.projectModeOverview'),
                      },
                    ]}
                  />
                )}
              </Show>
            </div>
            <Show when={host.openInProjects && project().initiativeId}>
              <Button
                variant="ghost"
                size="xs"
                class="shrink-0 gap-1 text-xs text-ink-muted hover:text-ink"
                onClick={() => {
                  const id = project().initiativeId;
                  if (id) host.openInProjects?.(id);
                }}
              >
                <span>{t('drive.openInProjects')}</span>
                <ArrowSquareOutIcon class="size-3.5" aria-hidden="true" />
              </Button>
            </Show>
          </div>
        )}
      </Show>

      <Show when={display.isSearching() ? activeFolder() : undefined}>
        {(folder) => (
          <div class="flex shrink-0 items-center gap-2 border-b border-edge-muted bg-panel/60 px-4 py-1.5 text-xs text-ink-muted">
            <span class="truncate">
              {t('drive.searchingInFolder', { name: folder().name })}
            </span>
            <span aria-hidden="true" class="text-ink-subtle">
              ·
            </span>
            <Button
              variant="ghost"
              size="xs"
              class="shrink-0 text-xs font-medium text-accent hover:text-accent"
              onClick={() => state.searchAllDrive()}
            >
              {t('drive.searchAllDrive')}
            </Button>
          </div>
        )}
      </Show>

      <Show when={showFilters()}>
        <DriveDesktopFilterBar
          registerOpenFilter={(open) => {
            openFilterFn = open;
          }}
        />
      </Show>
    </>
  );
}
