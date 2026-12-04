import {
  CREATABLE_BLOCKS,
  type CreatableName,
  runCreateAction,
} from '@app/features/command/Launcher';
import { DriveFileDropzone } from '@app/features/drive-view/components/drive-file-dropzone';
import { InlineNameInput } from '@app/features/drive-view/components/redesign/inline-name-input';
import { driveKindLabel } from '@app/features/drive-view/components/redesign/kind-label';
import {
  driveItemKind,
  orderDriveDisplayItems,
} from '@app/features/drive-view/core/drive-items';
import { folderAncestors } from '@app/features/drive-view/core/folder-tree';
import { createDriveFolderContentsSource } from '@app/features/drive-view/queries/drive-folder-contents';
import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { createMoveEntitiesToFolder } from '@app/features/entity/bulk-edit/move-entities-to-folder';
import {
  createFolderDropTargets,
  FolderDropZone,
  makeFavoriteAction,
  makeShareAction,
} from '@app/features/next-soup/actions';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { t } from '@app/lib/i18n';
import { useHandleFileUpload } from '@app/util/handleFileUpload';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { EntityIcon } from '@core/component/EntityIcon';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { handleFileFolderDrop, openFilePicker } from '@core/util/upload';
import {
  createEntityDraggable,
  createRenameDssEntityMutation,
  type EntityData,
  EntityRowIcon,
  formatRelativeTimestamp,
} from '@entity';
import ShareIcon from '@icon/share.svg';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import DotsIcon from '@icon/system/regular/dots-three.svg';
import FilePlusIcon from '@icon/system/regular/file-plus.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import ListIcon from '@icon/system/regular/list.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import SquaresFourIcon from '@icon/system/regular/squares-four.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import { useTagSets, useTagSetsReady } from '@property/tags/tag-sets-context';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { trashEntity } from '@queries/storage/entity-mutations';
import {
  createGraphqlFoldersQuery,
  refreshActiveGraphqlFoldersQueries,
} from '@queries/storage/graphql-folders';
import { createProject } from '@queries/storage/projects';
import type { EntityRefInput } from '@service-storage/graphql/generated/graphql';
import { Button, cn, Dropdown } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import type { ProjectsContext } from '../context/projects-context';
import { canEditProject, type ProjectDetail } from '../core/project';

const PROJECT_CREATABLE: readonly CreatableName[] = [
  'md',
  'spreadsheet',
  'canvas',
  'database',
  'form',
];

function toTrashRef(entity: EntityData): EntityRefInput | undefined {
  if (entity.type === 'document') return { type: 'DOCUMENT', id: entity.id };
  if (entity.type === 'project') return { type: 'PROJECT', id: entity.id };
  if (entity.type === 'chat') return { type: 'CHAT', id: entity.id };
  if (entity.type === 'database') return { type: 'DATABASE', id: entity.id };
  if (entity.type === 'form') return { type: 'FORM', id: entity.id };
  return undefined;
}

/**
 * Embedded Files tab for a Project: shows the project's backing folder and any
 * nested subfolders/documents/databases/forms with project-rooted breadcrumbs,
 * inline subfolder creation, drag-and-drop move/upload, search, and sharing.
 */
export function ProjectFilesTab(props: {
  project: ProjectDetail;
  commands: ReturnType<ProjectsContext['createCommands']>;
}) {
  const userId = useUserId();
  const panel = useSplitPanelOrThrow();
  const layout = useSplitLayout();
  const notificationSource = useGlobalNotificationSource();
  const tagSets = useTagSets();
  const tagSetsReady = useTagSetsReady();
  const foldersQuery = createGraphqlFoldersQuery();
  const shareAction = makeShareAction();
  const favoriteAction = makeFavoriteAction();
  const renameMutation = createRenameDssEntityMutation();
  const moveEntities = createMoveEntitiesToFolder('project_files_tab');

  const [ensuredFolderId, setEnsuredFolderId] = createSignal<string>();
  const [ensuring, setEnsuring] = createSignal(false);
  const [ensureFailed, setEnsureFailed] = createSignal(false);
  const [currentFolderId, setCurrentFolderId] = createSignal<string>();
  const [search, setSearch] = createSignal('');
  const [viewMode, setViewMode] = createSignal<'list' | 'grid'>('list');
  const [creatingSubfolder, setCreatingSubfolder] = createSignal(false);
  const [renamingId, setRenamingId] = createSignal<string>();

  const rootFolderId = () => props.project.folderId ?? ensuredFolderId();
  const activeFolderId = () => currentFolderId() ?? rootFolderId();

  // Lazily provision a backing folder for legacy projects that don't have one yet.
  createEffect(
    on(
      () => [props.project.id, props.project.folderId] as const,
      ([projectId, existingFolderId]) => {
        setCurrentFolderId(undefined);
        setSearch('');
        setCreatingSubfolder(false);
        setRenamingId(undefined);
        setEnsureFailed(false);
        if (existingFolderId) {
          setEnsuredFolderId(existingFolderId);
          return;
        }
        if (!props.commands.ensureFolder) return;
        setEnsuring(true);
        fireAndForget(
          props.commands
            .ensureFolder(projectId)
            .then((folderId) => {
              if (props.project.id === projectId) setEnsuredFolderId(folderId);
            })
            .catch(() => {
              if (props.project.id === projectId) setEnsureFailed(true);
            })
            .finally(() => {
              if (props.project.id === projectId) setEnsuring(false);
            }),
          'project-files-ensure-folder'
        );
      }
    )
  );

  const contents = createDriveFolderContentsSource({
    folderId: () => activeFolderId() ?? null,
    sort: () => 'updated_at',
    sortDirection: () => 'desc',
    userId: () => (activeFolderId() ? userId() : undefined),
    tagSets,
    tagSetsReady,
    notificationSource,
  });

  const upload = useHandleFileUpload({
    get projectId() {
      return activeFolderId();
    },
  });

  const folderBreadcrumbs = createMemo(() => {
    const root = rootFolderId();
    const active = activeFolderId();
    if (!root || !active || root === active) return [];
    const chain = folderAncestors(foldersQuery.data ?? [], active);
    const rootIndex = chain.findIndex((entry) => entry.id === root);
    return rootIndex >= 0 ? chain.slice(rootIndex + 1) : chain;
  });

  const displayedEntities = createMemo(() => {
    if (!activeFolderId()) return [];
    const term = search().trim().toLocaleLowerCase();
    const raw = contents.items().map((row) => row.entity);
    const filtered = term
      ? raw.filter((entity) => entity.name.toLocaleLowerCase().includes(term))
      : raw;
    return orderDriveDisplayItems(filtered, {
      foldersFirst: true,
      sort: 'updated_at',
      direction: 'desc',
    });
  });

  const canWrite = () => canEditProject(props.project);

  const openEntity = (entity: EntityData, event?: MouseEvent) => {
    if (entity.type === 'project') {
      setCurrentFolderId(entity.id);
      setSearch('');
      return;
    }
    fireAndForget(
      openEntityInSplitFromUnifiedList(entity, {
        splitHandle: panel.handle,
        openInNewSplit: Boolean(
          event?.shiftKey || event?.metaKey || event?.ctrlKey
        ),
      }),
      'project-files-open'
    );
  };

  const handleMove = async (
    entities: readonly EntityData[],
    destinationFolderId: string | null,
    destinationName: string
  ) => {
    if (!destinationFolderId || entities.length === 0) return false;
    try {
      await moveEntities([...entities], {
        id: destinationFolderId,
        name: destinationName,
      });
      await Promise.allSettled([
        refreshActiveGraphqlSoupQueries(),
        refreshActiveGraphqlFoldersQueries(),
      ]);
      toast.success(
        t('drive.toastMoved', {
          count: entities.length,
          destination: destinationName,
        })
      );
      return true;
    } catch {
      toast.failure(t('entityActions.toastMoveToFolderFailed'));
      return false;
    }
  };

  const createDropTarget = createFolderDropTargets({
    onMove: handleMove,
  });

  const handleCreateSubfolder = async (name: string) => {
    const parentId = activeFolderId();
    const trimmed = name.trim();
    if (!parentId || !trimmed) {
      setCreatingSubfolder(false);
      return;
    }
    const id = await createProject({
      name: trimmed,
      parentId,
      source: 'project_files_tab',
    });
    setCreatingSubfolder(false);
    if (!id) {
      toast.failure(t('drive.toastFolderCreateFailed'));
      return;
    }
    await Promise.allSettled([
      refreshActiveGraphqlFoldersQueries(),
      refreshActiveGraphqlSoupQueries(),
    ]);
  };

  const handleCreateItem = (blockName: CreatableName) => {
    const folderId = activeFolderId();
    if (!folderId) return;
    runCreateAction(blockName, {
      projectId: folderId,
      source: 'drive',
      destination: props.project.name,
      openCreated: (created) => {
        if (created.blockName === 'database' || created.blockName === 'form') {
          const stub = {
            id: created.id,
            type: created.blockName,
            name: created.blockName,
          } as EntityData;
          fireAndForget(
            moveEntities([stub], { id: folderId, name: props.project.name }),
            'project-files-file-created'
          );
        }
        return false;
      },
    });
  };

  const handleRename = async (entity: EntityData, nextName: string) => {
    const trimmed = nextName.trim();
    setRenamingId(undefined);
    if (!trimmed || trimmed === entity.name) return;
    try {
      await renameMutation.mutateAsync({ entity, newName: trimmed });
      await Promise.allSettled([
        refreshActiveGraphqlSoupQueries(),
        refreshActiveGraphqlFoldersQueries(),
      ]);
      toast.success(t('entityActions.toastRenamed'));
    } catch {
      toast.failure(t('entityActions.toastFolderUpdateFailed'));
    }
  };

  const handleTrash = async (entity: EntityData) => {
    const ref = toTrashRef(entity);
    if (!ref) return;
    try {
      await trashEntity(ref);
      await Promise.allSettled([
        refreshActiveGraphqlSoupQueries(),
        refreshActiveGraphqlFoldersQueries(),
      ]);
      toast.success(t('drive.toastTrashed', { count: 1 }));
    } catch {
      toast.failure(t('drive.toastTrashFailed'));
    }
  };

  const creatableOptions = createMemo(() =>
    PROJECT_CREATABLE.flatMap((blockName) => {
      const found = CREATABLE_BLOCKS.find(
        (block) => block.blockName === blockName
      );
      return found ? [found] : [];
    })
  );

  const EntityMenu = (menuProps: { entity: EntityData }) => {
    const isOwner = () => menuProps.entity.ownerId === userId();
    const isBackingProject = () =>
      menuProps.entity.type === 'project' &&
      Boolean(menuProps.entity.initiativeId);
    return (
      <Dropdown placement="bottom-end">
        <Dropdown.Trigger
          as={Button}
          variant="ghost"
          size="icon-xs"
          aria-label={t('drive.moreActions')}
        >
          <DotsIcon class="size-3.5" aria-hidden="true" />
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-44">
          <Dropdown.Item onSelect={() => openEntity(menuProps.entity)}>
            <span>
              {menuProps.entity.type === 'project'
                ? t('drive.openFolder')
                : t('drive.openFullView')}
            </span>
          </Dropdown.Item>
          <Show when={isOwner()}>
            <Dropdown.Item onSelect={() => setRenamingId(menuProps.entity.id)}>
              <PencilIcon class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{t('drive.rename')}</span>
            </Dropdown.Item>
            <Dropdown.Item
              onSelect={() =>
                openBulkEditModal({
                  view: 'moveToProject',
                  entities: [menuProps.entity],
                  onFinish: () =>
                    fireAndForget(
                      Promise.allSettled([
                        refreshActiveGraphqlSoupQueries(),
                        refreshActiveGraphqlFoldersQueries(),
                      ]),
                      'project-files-move'
                    ),
                })
              }
            >
              <FolderIcon class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{t('drive.move')}</span>
            </Dropdown.Item>
          </Show>
          <Dropdown.Item
            onSelect={() =>
              fireAndForget(
                shareAction.execute([menuProps.entity]),
                'project-files-share'
              )
            }
          >
            <ShareIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t('drive.share')}</span>
          </Dropdown.Item>
          <Dropdown.Item
            onSelect={() =>
              fireAndForget(
                favoriteAction.execute([menuProps.entity]),
                'project-files-star'
              )
            }
          >
            <StarIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t('drive.star')}</span>
          </Dropdown.Item>
          <Show when={isOwner() && !isBackingProject()}>
            <Dropdown.Separator />
            <Dropdown.Item
              class="text-failure-ink"
              onSelect={() =>
                fireAndForget(
                  handleTrash(menuProps.entity),
                  'project-files-trash'
                )
              }
            >
              <TrashIcon class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{t('drive.moveToTrash')}</span>
            </Dropdown.Item>
          </Show>
        </Dropdown.Content>
      </Dropdown>
    );
  };

  return (
    <div
      data-project-files-tab=""
      class="flex size-full min-h-0 flex-col overflow-hidden"
    >
      {/* Toolbar: project-rooted breadcrumbs, search, view toggle, + New, Open in Drive */}
      <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge-muted px-4 py-2">
        <nav
          aria-label={t('tabs.project-files')}
          class="flex min-w-0 items-center gap-1 text-sm"
        >
          <button
            type="button"
            class={cn(
              'inline-flex max-w-48 items-center gap-1.5 rounded-md px-2 py-1 font-medium transition-colors',
              folderBreadcrumbs().length === 0
                ? 'text-ink'
                : 'text-ink-muted hover:bg-hover hover:text-ink'
            )}
            onClick={() => setCurrentFolderId(undefined)}
          >
            <EntityIcon
              targetType="initiative"
              appearance={props.project.appearance}
              size="xs"
            />
            <span class="truncate">{props.project.name}</span>
          </button>
          <For each={folderBreadcrumbs()}>
            {(segment, index) => (
              <>
                <CaretRightIcon
                  class="size-3 shrink-0 text-ink-subtle"
                  aria-hidden="true"
                />
                <button
                  type="button"
                  class={cn(
                    'max-w-44 truncate rounded-md px-2 py-1 text-sm transition-colors',
                    index() === folderBreadcrumbs().length - 1
                      ? 'font-medium text-ink'
                      : 'text-ink-muted hover:bg-hover hover:text-ink'
                  )}
                  onClick={() => setCurrentFolderId(segment.id)}
                >
                  {segment.name}
                </button>
              </>
            )}
          </For>
        </nav>

        <div class="ml-auto flex shrink-0 items-center gap-2">
          <div class="relative flex items-center">
            <SearchIcon
              class="pointer-events-none absolute left-2.5 size-3.5 text-ink-muted"
              aria-hidden="true"
            />
            <input
              type="search"
              value={search()}
              onInput={(event) => setSearch(event.currentTarget.value)}
              placeholder={t('drive.searchFolderPlaceholder', {
                name: props.project.name,
              })}
              class="h-8 w-44 rounded-lg border border-edge-muted bg-surface pl-8 pr-2.5 text-xs text-ink outline-none placeholder:text-ink-placeholder focus:border-accent"
            />
          </div>

          <div class="flex items-center rounded-lg border border-edge-muted p-0.5">
            <Button
              variant={viewMode() === 'list' ? 'secondary' : 'ghost'}
              size="icon-xs"
              aria-label={t('drive.viewList')}
              aria-pressed={viewMode() === 'list'}
              onClick={() => setViewMode('list')}
            >
              <ListIcon class="size-3.5" aria-hidden="true" />
            </Button>
            <Button
              variant={viewMode() === 'grid' ? 'secondary' : 'ghost'}
              size="icon-xs"
              aria-label={t('drive.viewGrid')}
              aria-pressed={viewMode() === 'grid'}
              onClick={() => setViewMode('grid')}
            >
              <SquaresFourIcon class="size-3.5" aria-hidden="true" />
            </Button>
          </div>

          <Show when={canWrite() && activeFolderId()}>
            <Dropdown placement="bottom-end">
              <Dropdown.Trigger as={Button} variant="primary" size="xs">
                <PlusIcon class="size-3.5" aria-hidden="true" />
                <span>{t('drive.createSheetLabel')}</span>
              </Dropdown.Trigger>
              <Dropdown.Content class="min-w-48">
                <Dropdown.Item onSelect={() => setCreatingSubfolder(true)}>
                  <FolderPlusIcon
                    class="size-3.5 shrink-0"
                    aria-hidden="true"
                  />
                  <span>{t('drive.newSubfolder')}</span>
                </Dropdown.Item>
                <Dropdown.Separator />
                <For each={creatableOptions()}>
                  {(option) => (
                    <Dropdown.Item
                      onSelect={() => handleCreateItem(option.blockName)}
                    >
                      <FilePlusIcon
                        class="size-3.5 shrink-0"
                        aria-hidden="true"
                      />
                      <span>{option.label}</span>
                    </Dropdown.Item>
                  )}
                </For>
                <Dropdown.Separator />
                <Dropdown.Item
                  onSelect={() =>
                    openFilePicker(
                      { multiple: true, nativeUpload: true },
                      async (files) => {
                        await upload(files, false);
                      }
                    )
                  }
                >
                  <UploadIcon class="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{t('drive.uploadFiles')}</span>
                </Dropdown.Item>
              </Dropdown.Content>
            </Dropdown>
          </Show>

          <Show when={activeFolderId()}>
            {(folderId) => (
              <Button
                variant="ghost"
                size="xs"
                onClick={() =>
                  layout.openWithSplit({ type: 'project', id: folderId() })
                }
              >
                <span>{t('drive.openInDrive')}</span>
                <ArrowSquareOutIcon class="size-3.5" aria-hidden="true" />
              </Button>
            )}
          </Show>
        </div>
      </div>

      {/* Main file browser area */}
      <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
        <Switch>
          <Match when={ensuring() || (!activeFolderId() && !ensureFailed())}>
            <div class="flex flex-1 items-center justify-center gap-2 text-sm text-ink-muted">
              <SpinnerIcon class="size-4 animate-spin" aria-hidden="true" />
              <span>{t('drive.projectFilesLoading')}</span>
            </div>
          </Match>
          <Match when={ensureFailed()}>
            <div class="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center text-sm text-ink-muted">
              <p>{t('drive.loadFailed')}</p>
            </div>
          </Match>
          <Match when={true}>
            <FolderDropZone folderId={activeFolderId()} onMove={handleMove}>
              <DriveFileDropzone
                onDrop={(files, folders) =>
                  fireAndForget(
                    handleFileFolderDrop(files, folders, upload),
                    'project-files-drop'
                  )
                }
              >
                <div class="flex size-full min-h-0 flex-col overflow-y-auto px-4 py-3">
                  <Show when={creatingSubfolder()}>
                    <div class="mb-2 flex h-10 items-center gap-2 rounded-lg border border-accent/50 bg-panel px-3">
                      <FolderIcon
                        class="size-4 shrink-0 text-accent"
                        aria-hidden="true"
                      />
                      <InlineNameInput
                        initialValue=""
                        isFolder
                        placeholder={t('drive.folderNamePlaceholder')}
                        ariaLabel={t('drive.newFolderInputLabel')}
                        onCommit={(name) =>
                          fireAndForget(
                            handleCreateSubfolder(name),
                            'project-files-subfolder'
                          )
                        }
                        onCancel={() => setCreatingSubfolder(false)}
                      />
                    </div>
                  </Show>

                  <Show
                    when={
                      !contents.isLoading() || displayedEntities().length > 0
                    }
                    fallback={
                      <div class="flex flex-1 items-center justify-center gap-2 text-sm text-ink-muted">
                        <SpinnerIcon
                          class="size-4 animate-spin"
                          aria-hidden="true"
                        />
                        <span>{t('drive.loadingFiles')}</span>
                      </div>
                    }
                  >
                    <Show
                      when={displayedEntities().length > 0}
                      fallback={
                        <div class="flex flex-1 flex-col items-center justify-center gap-3 py-16 text-center">
                          <div class="flex size-12 items-center justify-center rounded-2xl bg-inset text-ink-muted">
                            <FolderIcon class="size-6" aria-hidden="true" />
                          </div>
                          <div class="flex flex-col gap-1">
                            <p class="text-sm font-medium text-ink">
                              {search().trim()
                                ? t('drive.emptySearchTitle')
                                : t('drive.projectFilesEmptyTitle')}
                            </p>
                            <p class="max-w-sm text-xs text-ink-muted">
                              {search().trim()
                                ? t('drive.emptySearchDescription')
                                : t('drive.projectFilesEmptyDescription')}
                            </p>
                          </div>
                          <Show when={!search().trim() && canWrite()}>
                            <div class="mt-1 flex items-center gap-2">
                              <Button
                                variant="secondary"
                                size="sm"
                                onClick={() => handleCreateItem('md')}
                              >
                                <FilePlusIcon
                                  class="size-4"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.createDocument')}</span>
                              </Button>
                              <Button
                                variant="ghost"
                                size="sm"
                                onClick={() => setCreatingSubfolder(true)}
                              >
                                <FolderPlusIcon
                                  class="size-4"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.newSubfolder')}</span>
                              </Button>
                            </div>
                          </Show>
                        </div>
                      }
                    >
                      <Show
                        when={viewMode() === 'grid'}
                        fallback={
                          <div
                            role="grid"
                            class="flex flex-col divide-y divide-edge-muted/60"
                          >
                            <For each={displayedEntities()}>
                              {(entity) => {
                                const isFolder = entity.type === 'project';
                                const dropTarget = isFolder
                                  ? createDropTarget?.(() => entity.id)
                                  : undefined;
                                const attachDrag = createEntityDraggable({
                                  entity,
                                  splitId: panel.handle.id,
                                  instanceKey: 'project-files-list',
                                });
                                return (
                                  <div
                                    ref={(el) => {
                                      dropTarget?.ref(el);
                                      attachDrag(el);
                                    }}
                                    role="row"
                                    data-project-file-row={entity.id}
                                    class={cn(
                                      'group/pfrow flex h-11 min-w-0 cursor-pointer items-center gap-3 rounded-lg px-3 text-sm transition-colors hover:bg-hover/60',
                                      dropTarget?.isOver() &&
                                        'bg-accent/12 outline-2 -outline-offset-2 outline-accent'
                                    )}
                                    onClick={(event) =>
                                      openEntity(entity, event)
                                    }
                                  >
                                    <span class="flex size-5 shrink-0 items-center justify-center">
                                      <EntityRowIcon entity={entity} />
                                    </span>
                                    <div class="min-w-0 flex-1">
                                      <Show
                                        when={renamingId() === entity.id}
                                        fallback={
                                          <span
                                            class={cn(
                                              'block truncate',
                                              isFolder
                                                ? 'font-medium text-ink'
                                                : 'text-ink'
                                            )}
                                          >
                                            {entity.name}
                                          </span>
                                        }
                                      >
                                        <div
                                          onClick={(e) => e.stopPropagation()}
                                        >
                                          <InlineNameInput
                                            initialValue={entity.name}
                                            isFolder={isFolder}
                                            ariaLabel={t(
                                              'drive.renameInputLabel',
                                              { name: entity.name }
                                            )}
                                            onCommit={(nextName) =>
                                              fireAndForget(
                                                handleRename(entity, nextName),
                                                'project-files-rename'
                                              )
                                            }
                                            onCancel={() =>
                                              setRenamingId(undefined)
                                            }
                                          />
                                        </div>
                                      </Show>
                                    </div>
                                    <span class="hidden w-24 shrink-0 truncate text-xs text-ink-muted sm:block">
                                      {driveKindLabel(driveItemKind(entity))}
                                    </span>
                                    <span class="hidden w-24 shrink-0 text-right text-xs tabular-nums text-ink-muted md:block">
                                      <Show when={entity.updatedAt}>
                                        {(date) =>
                                          formatRelativeTimestamp(date())
                                        }
                                      </Show>
                                    </span>
                                    <div
                                      class="shrink-0 opacity-0 transition-opacity group-hover/pfrow:opacity-100 focus-within:opacity-100"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      <EntityMenu entity={entity} />
                                    </div>
                                  </div>
                                );
                              }}
                            </For>
                          </div>
                        }
                      >
                        <div class="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
                          <For each={displayedEntities()}>
                            {(entity) => (
                              <div
                                role="button"
                                tabIndex={0}
                                data-project-file-card={entity.id}
                                class="group/pfcard flex min-w-0 cursor-pointer items-center gap-3 rounded-xl border border-edge-muted bg-panel px-3.5 py-3 transition-colors hover:bg-hover"
                                onClick={(event) => openEntity(entity, event)}
                              >
                                <span class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-inset">
                                  <EntityRowIcon
                                    entity={entity}
                                    class="size-5"
                                  />
                                </span>
                                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                                  <span class="truncate text-sm font-medium text-ink">
                                    {entity.name}
                                  </span>
                                  <span class="truncate text-xs text-ink-muted">
                                    {driveKindLabel(driveItemKind(entity))}
                                  </span>
                                </div>
                                <div
                                  class="shrink-0 opacity-0 transition-opacity group-hover/pfcard:opacity-100 focus-within:opacity-100"
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  <EntityMenu entity={entity} />
                                </div>
                              </div>
                            )}
                          </For>
                        </div>
                      </Show>
                    </Show>
                  </Show>
                </div>
              </DriveFileDropzone>
            </FolderDropZone>
          </Match>
        </Switch>
      </div>
    </div>
  );
}
