import { createListController } from '@app/components/list';
import {
  createFolderDropTargets,
  resolveEntityActionViewContext,
  toEntityActionListState,
} from '@app/features/next-soup/actions';
import { SoupEntityContextMenu } from '@app/features/soup';
import { t } from '@app/lib/i18n';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { MenuItem } from '@core/component/ContextMenu';
import { toast } from '@core/component/Toast/Toast';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEditableInput } from '@core/util/isEditableInput';
import {
  createEntityDraggable,
  type EntityData,
  EntityDragSelectionContext,
  EntityRowIcon,
  formatRelativeTimestamp,
  MultiSelectCheckbox,
  OwnerLabel,
} from '@entity';
import ShareIcon from '@icon/share.svg';
import StarFillIcon from '@icon/system/fill/star-fill.svg';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import DotsIcon from '@icon/system/regular/dots-three.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UserIcon from '@icon/system/regular/user.svg';
import UsersThreeIcon from '@icon/system/regular/users-three.svg';
import { Key } from '@solid-primitives/keyed';
import { Button, ComposerSurface, cn, Dropdown, Skeleton, Tooltip } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import {
  DriveLoadingMoreRows,
  DriveRedesignEmptyState,
} from '../../components/redesign/drive-empty-state';
import { DriveGroupHeader } from '../../components/redesign/drive-group-header';
import {
  DriveSectionLoadMore,
  DriveSectionsLoadMore,
} from '../../components/redesign/drive-section-load-more';
import { DriveSelectionToolbar } from '../../components/redesign/drive-selection-toolbar';
import { InlineNameInput } from '../../components/redesign/inline-name-input';
import { KeepTextFieldMenu } from '../../components/redesign/keep-text-field-menu';
import {
  driveKindExtensionBadge,
  driveKindLabel,
} from '../../components/redesign/kind-label';
import { ShareProvenanceBadge } from '../../components/redesign/share-provenance-badge';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import {
  driveItemKind,
  partitionFoldersAndFiles,
} from '../../core/drive-items';
import { isOptimisticFolderId } from '../../core/drive-optimistic-folders';
import {
  type GridBand,
  gridBandsNextIndex,
  gridNextIndex,
} from '../../core/drive-view-mode';
import { folderAncestors } from '../../core/folder-tree';
import { createDriveBrowseState } from '../../primitives/drive-browse-state';
import {
  type DriveDisplayRow,
  useDriveDisplayItems,
} from '../shared/use-drive-display-items';

function GridCardMenu(props: {
  row: DriveDisplayRow;
  onActivate: () => void;
  onStartRename: () => void;
}) {
  const { host } = useDriveRedesign();
  const canMutate = () => host.canMutateEntity(props.row.entity);
  const initiativeId = () =>
    props.row.entity.type === 'project'
      ? (props.row.entity.initiativeId ?? undefined)
      : undefined;

  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        as={Button}
        variant="ghost"
        size="icon-xs"
        aria-label={t('drive.moreActions')}
        class="bg-panel/80 backdrop-blur-xs"
      >
        <DotsIcon class="size-3.5" aria-hidden="true" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-44">
        <Dropdown.Item onSelect={props.onActivate}>
          <span>
            {props.row.isFolder
              ? t('drive.openFolder')
              : t('drive.openFullView')}
          </span>
        </Dropdown.Item>
        <Show
          when={
            initiativeId() && host.openInProjects ? initiativeId() : undefined
          }
        >
          {(initId) => (
            <Dropdown.Item onSelect={() => host.openInProjects?.(initId())}>
              <ArrowSquareOutIcon
                class="size-3.5 shrink-0"
                aria-hidden="true"
              />
              <span>{t('drive.openInProjects')}</span>
            </Dropdown.Item>
          )}
        </Show>
        <Show when={canMutate()}>
          <Dropdown.Item onSelect={props.onStartRename}>
            <PencilIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t('drive.rename')}</span>
          </Dropdown.Item>
          <Dropdown.Item
            onSelect={() => host.openMoveDialog([props.row.entity])}
          >
            <FolderIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t('drive.move')}</span>
          </Dropdown.Item>
        </Show>
        <Dropdown.Item onSelect={() => host.shareEntities([props.row.entity])}>
          <ShareIcon class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{t('drive.share')}</span>
        </Dropdown.Item>
        <Show when={!initiativeId()}>
          <Dropdown.Item
            onSelect={() =>
              fireAndForget(
                host.duplicateEntities([props.row.entity]),
                'drive-grid-dup'
              )
            }
          >
            <span>{t('drive.duplicate')}</span>
          </Dropdown.Item>
        </Show>
        <Show when={canMutate()}>
          <Dropdown.Separator />
          <Dropdown.Item
            class="text-failure-ink data-highlighted:text-failure-ink"
            onSelect={() => {
              const initId = initiativeId();
              if (initId && host.deleteProject) {
                fireAndForget(
                  host.deleteProject(initId, props.row.entity.name),
                  'drive-grid-delete-project'
                );
                return;
              }
              fireAndForget(
                host.trashEntitiesWithUndo([props.row.entity]),
                'drive-grid-trash'
              );
            }}
          >
            <TrashIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>
              {initiativeId()
                ? t('drive.deleteProject')
                : t('drive.moveToTrash')}
            </span>
          </Dropdown.Item>
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );
}

function FolderGridCard(props: {
  row: DriveDisplayRow;
  focused: boolean;
  selected: boolean;
  hasAnySelection: boolean;
  selectedEntities: () => EntityData[];
  onClearSelection: () => void;
  splitId: string;
  createDropTarget?: ReturnType<typeof createFolderDropTargets>;
  onFocus: () => void;
  onToggleSelect: (shiftKey: boolean) => void;
  onActivate: (event?: MouseEvent) => void;
}) {
  const { actions } = useDriveView();
  const { inlineEdit, host, shareProvenance } = useDriveRedesign();
  const isShared = () => {
    const ownerId =
      'ownerId' in props.row.entity ? props.row.entity.ownerId : undefined;
    const viewerId = actions.userId();
    return Boolean(ownerId && viewerId && ownerId !== viewerId);
  };
  const isPendingFolder = () => isOptimisticFolderId(props.row.id);
  const provenance = () =>
    isShared() ? shareProvenance?.get(props.row.entity) : undefined;
  const starred = () => host.isStarred(props.row.entity);
  const dropTarget = props.createDropTarget?.(() =>
    isPendingFolder() ? undefined : props.row.id
  );

  const attachDrag = createEntityDraggable({
    get entity() {
      return props.row.entity;
    },
    splitId: props.splitId,
    instanceKey: 'grid-folder',
    selection: {
      entities: () =>
        props.selected ? props.selectedEntities() : [props.row.entity],
      selected: props.selectedEntities,
      clear: props.onClearSelection,
    },
  });

  const isRenamingHere = () => {
    const target = inlineEdit.renaming();
    return target?.surface === 'grid' && target.id === props.row.id;
  };

  const startRename = () => {
    if (!host.canMutateEntity(props.row.entity)) return;
    inlineEdit.startRename({
      id: props.row.id,
      name: props.row.entity.name,
      isFolder: true,
      surface: 'grid',
    });
  };

  return (
    <ComposerSurface
      as="div"
      ref={(el: HTMLDivElement) => {
        if (!isPendingFolder()) {
          dropTarget?.ref(el);
          attachDrag(el);
        }
      }}
      role="gridcell"
      aria-selected={props.selected}
      aria-busy={isPendingFolder() || undefined}
      data-drive-card-id={props.row.id}
      class={cn(
        'group/card relative z-[1] flex h-13 min-w-0 items-center gap-2.5 rounded-xl px-3 transition-colors select-none',
        isPendingFolder()
          ? 'opacity-60 cursor-default pointer-events-none'
          : 'not-touch:hover:bg-hover',
        !isPendingFolder() &&
          (props.selected
            ? 'bg-accent/10 ring-2 ring-accent'
            : props.focused && 'bg-hover ring-1 ring-accent/45'),
        !isPendingFolder() &&
          dropTarget?.isOver() &&
          'bg-accent/14 ring-2 ring-accent'
      )}
      onClick={(event: MouseEvent) => {
        if (isPendingFolder()) return;
        if (event.metaKey || event.ctrlKey || event.shiftKey) {
          props.onFocus();
          props.onToggleSelect(event.shiftKey);
          return;
        }
        props.onFocus();
        props.onActivate(event);
      }}
    >
      <div
        class="group/icon relative flex size-7 shrink-0 items-center justify-center rounded-lg bg-inset/70 text-ink"
        onClick={(event) => {
          if (props.selected || props.hasAnySelection) event.stopPropagation();
        }}
      >
        <span
          class={cn(
            'flex items-center justify-center transition-opacity',
            props.selected || props.hasAnySelection
              ? 'opacity-0'
              : 'opacity-100 group-hover/icon:opacity-0 group-focus-within/icon:opacity-0'
          )}
        >
          <EntityRowIcon entity={props.row.entity} class="size-4" />
        </span>
        <div
          class={cn(
            'absolute inset-0 flex items-center justify-center transition-opacity',
            props.selected || props.hasAnySelection
              ? 'opacity-100'
              : 'opacity-0 group-hover/icon:opacity-100 group-focus-within/icon:opacity-100'
          )}
          onClick={(event) => event.stopPropagation()}
        >
          <MultiSelectCheckbox
            showBorder
            checked={props.selected}
            onChecked={(_checked, shiftKey) =>
              props.onToggleSelect(Boolean(shiftKey))
            }
          />
        </div>
      </div>

      <div class="flex min-w-0 flex-1 flex-col gap-0.5">
        <Show
          when={isRenamingHere()}
          fallback={
            <Tooltip label={props.row.entity.name} class="min-w-0 max-w-full">
              <span class="block truncate text-sm leading-5 font-medium text-ink">
                {props.row.entity.name || t('drive.folderNamePlaceholder')}
              </span>
            </Tooltip>
          }
        >
          <InlineNameInput
            initialValue={props.row.entity.name}
            isFolder
            ariaLabel={t('drive.renameInputLabel', {
              name: props.row.entity.name,
            })}
            disabled={inlineEdit.isPending()}
            onCommit={(nextName) =>
              inlineEdit.runCommit(async () => {
                return host.renameEntityInline(props.row.entity, nextName);
              })
            }
            onCancel={inlineEdit.cancelRename}
          />
        </Show>
        <div class="flex min-w-0 items-center gap-1.5 text-xs leading-4 text-ink-muted">
          <Show
            when={props.row.subfolderCount > 0}
            fallback={
              <span class="shrink-0 whitespace-nowrap">
                {driveKindLabel(driveItemKind(props.row.entity))}
              </span>
            }
          >
            <span class="shrink-0 whitespace-nowrap">
              {driveItemKind(props.row.entity) === 'project'
                ? `${t('drive.kindProject')} · ${t('drive.subfolderCount', { count: props.row.subfolderCount })}`
                : t('drive.subfolderCount', {
                    count: props.row.subfolderCount,
                  })}
            </span>
          </Show>
          <Show when={isShared()}>
            <ShareProvenanceBadge
              provenance={provenance()}
              compact
              fallbackShared
            />
          </Show>
        </div>
      </div>

      <div
        class="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover/card:opacity-100 focus-within:opacity-100"
        onClick={(event) => event.stopPropagation()}
      >
        <Show when={starred()}>
          <StarFillIcon
            class="size-3 text-warning"
            aria-label={t('drive.starred')}
          />
        </Show>
        <GridCardMenu
          row={props.row}
          onActivate={() => props.onActivate()}
          onStartRename={startRename}
        />
      </div>
    </ComposerSurface>
  );
}

function FileGridCard(props: {
  row: DriveDisplayRow;
  focused: boolean;
  selected: boolean;
  selectedEntities: () => EntityData[];
  onClearSelection: () => void;
  splitId: string;
  onFocus: () => void;
  onToggleSelect: (shiftKey: boolean) => void;
  onActivate: (event?: MouseEvent) => void;
}) {
  const { actions } = useDriveView();
  const { inlineEdit, host, shareProvenance } = useDriveRedesign();
  const isShared = () => {
    const ownerId =
      'ownerId' in props.row.entity ? props.row.entity.ownerId : undefined;
    const viewerId = actions.userId();
    return Boolean(ownerId && viewerId && ownerId !== viewerId);
  };
  const provenance = () =>
    isShared() ? shareProvenance?.get(props.row.entity) : undefined;
  const starred = () => host.isStarred(props.row.entity);
  const kind = () => driveItemKind(props.row.entity);
  const fileType = () =>
    'fileType' in props.row.entity ? props.row.entity.fileType : undefined;
  const ownerId = () =>
    'ownerId' in props.row.entity ? props.row.entity.ownerId : undefined;
  const updatedAt = () =>
    props.row.entity.type === 'database' || props.row.entity.type === 'form'
      ? props.row.entity.createdAt
      : props.row.entity.updatedAt;
  let nameText!: HTMLDivElement;

  const attachDrag = createEntityDraggable({
    get entity() {
      return props.row.entity;
    },
    splitId: props.splitId,
    instanceKey: 'grid-file',
    selection: {
      entities: () =>
        props.selected ? props.selectedEntities() : [props.row.entity],
      selected: props.selectedEntities,
      clear: props.onClearSelection,
    },
  });

  const isRenamingHere = () => {
    const target = inlineEdit.renaming();
    return target?.surface === 'grid' && target.id === props.row.id;
  };

  const startRename = () => {
    if (!host.canMutateEntity(props.row.entity)) return;
    inlineEdit.startRename({
      id: props.row.id,
      name: props.row.entity.name,
      isFolder: false,
      surface: 'grid',
    });
  };

  return (
    <ComposerSurface
      as="div"
      ref={(el: HTMLDivElement) => attachDrag(el)}
      role="gridcell"
      aria-selected={props.selected}
      data-drive-card-id={props.row.id}
      class={cn(
        'group/card relative z-[1] flex min-w-0 flex-col overflow-hidden rounded-xl transition-colors select-none not-touch:hover:bg-hover',
        props.selected
          ? 'bg-accent/10 ring-2 ring-accent'
          : props.focused && 'bg-hover ring-1 ring-accent/45'
      )}
      onClick={(event: MouseEvent) => {
        if (event.metaKey || event.ctrlKey || event.shiftKey) {
          props.onFocus();
          props.onToggleSelect(event.shiftKey);
          return;
        }
        props.onFocus();
        props.onActivate(event);
      }}
    >
      {/* Visual preview stage */}
      <div class="relative flex h-22 w-full items-center justify-center border-b border-edge-muted/60 bg-ink/[0.03]">
        {/* Decorative miniature document sheet framing the entity icon */}
        <div class="flex size-11 flex-col items-center justify-center rounded-lg border border-edge-muted/80 bg-surface/90 shadow-xs transition-transform duration-150 group-hover/card:scale-105">
          <span class="size-5.5">
            <EntityRowIcon entity={props.row.entity} />
          </span>
        </div>

        <span class="absolute right-2.5 bottom-2 rounded-md border border-edge-muted/80 bg-surface/85 px-1.5 py-0.5 text-[10px] font-medium tracking-wide text-ink-muted">
          {driveKindExtensionBadge(kind(), fileType())}
        </span>

        {/* Top-left selection checkbox */}
        <div
          class={cn(
            'absolute top-2 left-2 flex size-6 items-center justify-center rounded-md bg-surface/85 backdrop-blur-xs transition-opacity',
            props.selected
              ? 'opacity-100'
              : 'opacity-0 group-hover/card:opacity-100 focus-within:opacity-100'
          )}
          onClick={(event) => event.stopPropagation()}
        >
          <MultiSelectCheckbox
            showBorder
            checked={props.selected}
            onChecked={(_checked, shiftKey) =>
              props.onToggleSelect(Boolean(shiftKey))
            }
          />
        </div>

        {/* Top-right Star, More actions */}
        <div
          class="absolute top-2 right-2 flex items-center gap-1 opacity-0 transition-opacity group-hover/card:opacity-100 focus-within:opacity-100"
          onClick={(event) => event.stopPropagation()}
        >
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={starred() ? t('drive.unstar') : t('drive.star')}
            class="bg-surface/85 backdrop-blur-xs"
            onClick={() =>
              fireAndForget(
                host.toggleStarEntities([props.row.entity]),
                'drive-grid-star'
              )
            }
          >
            <Show
              when={starred()}
              fallback={<StarIcon class="size-3.5" aria-hidden="true" />}
            >
              <StarFillIcon class="size-3.5 text-warning" aria-hidden="true" />
            </Show>
          </Button>
          <GridCardMenu
            row={props.row}
            onActivate={() => props.onActivate()}
            onStartRename={startRename}
          />
        </div>
      </div>

      {/* Card footer metadata */}
      <div class="flex min-w-0 flex-col gap-1 px-3 py-2.5">
        {/* Two title lines tall for the name or the rename field, so every
            card's metadata row sits at the same height */}
        <div class="flex min-h-9 min-w-0 items-start">
          <Show
            when={isRenamingHere()}
            fallback={
              <Tooltip
                label={props.row.entity.name}
                class="min-w-0 max-w-full"
                measureTarget={() => nameText}
              >
                <div
                  ref={nameText}
                  class="line-clamp-2 text-sm leading-4.5 font-medium text-ink"
                >
                  {props.row.entity.name}
                </div>
              </Tooltip>
            }
          >
            <InlineNameInput
              initialValue={props.row.entity.name}
              isFolder={false}
              ariaLabel={t('drive.renameInputLabel', {
                name: props.row.entity.name,
              })}
              disabled={inlineEdit.isPending()}
              onCommit={(nextName) =>
                inlineEdit.runCommit(async () => {
                  return host.renameEntityInline(props.row.entity, nextName);
                })
              }
              onCancel={inlineEdit.cancelRename}
            />
          </Show>
        </div>

        <div class="flex h-4.5 items-center justify-between gap-2 text-[11px] text-ink-muted">
          <div class="flex min-w-0 items-center gap-1.5">
            <OwnerLabel
              ownerId={ownerId()}
              iconOnly
              iconClass="size-4"
              suppressClick
            />
            <span class="truncate">{driveKindLabel(kind())}</span>
            <Show when={isShared()}>
              {/* Tight leading keeps the "Shared" fallback pill inside the
                  18px row, so every card matches the loading placeholder. */}
              <ShareProvenanceBadge
                provenance={provenance()}
                compact
                fallbackShared
                class="leading-tight"
              />
            </Show>
          </div>
          <Show when={updatedAt()}>
            {(date) => (
              <span class="shrink-0 tabular-nums">
                {formatRelativeTimestamp(date())}
              </span>
            )}
          </Show>
        </div>
      </div>
    </ComposerSurface>
  );
}

/** Loading placeholders at the file cards' size, in the Files band's columns. */
function FileCardsSkeleton() {
  return (
    <Skeleton.Root
      label={t('drive.loadingFiles')}
      class="flex size-full min-h-0 flex-col p-4"
    >
      <div class="grid grid-cols-[repeat(auto-fill,minmax(216px,1fr))] gap-2.5">
        <For each={[1, 2, 3, 4, 5, 6, 7, 8]}>
          {() => (
            <ComposerSurface
              as="div"
              class="flex flex-col overflow-hidden rounded-xl"
            >
              <Skeleton.Box radius="sm" class="h-22 w-full rounded-none" />
              <div class="flex flex-col gap-1 px-3 py-2.5">
                <div class="h-9">
                  <Skeleton.Line width="3/4" class="leading-4.5" />
                </div>
                <div class="flex h-4.5 items-center">
                  <Skeleton.Line size="xs" width="1/2" />
                </div>
              </div>
            </ComposerSurface>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}

export function DriveRedesignGrid(props: { onStartInlineFolder: () => void }) {
  const { state, source, sidebar, actions } = useDriveView();
  const { inlineEdit, host, registerSelection } = useDriveRedesign();
  const display = useDriveDisplayItems();
  const panel = useSplitPanelOrThrow();
  const createDropTarget = createFolderDropTargets({
    onMove: host.moveEntitiesWithUndo,
  });

  const [containerRef, setContainerRef] = createSignal<HTMLDivElement>();
  const [viewportRef, setViewportRef] = createSignal<HTMLDivElement>();
  createScrollTopFade(viewportRef);

  // Selection and collapsed groups start over with every change of Drive
  // state (navigation, search, filters, sort): state.value() builds a new
  // object each time, which the memo keeps until the next change. Rows are in
  // visual order, which hides collapsed groups.
  const browse = createDriveBrowseState({
    scope: createMemo(() => state.value()),
    rows: () => visualRows(),
  });
  const isGroupExpanded = browse.isGroupExpanded;
  const focusedId = browse.focusedId;
  const selectedRowEntities = browse.selectedEntities;
  const clearSelection = browse.clearSelection;

  const rows = display.items;
  // In card/grid view, always separate compact horizontal folder cards into
  // their own band above vertical file cards so their heights never mismatch.
  const splitBands = createMemo(() => {
    const { folders, files } = partitionFoldersAndFiles(
      rows().map((row) => ({ ...row, type: row.entity.type }))
    );
    return {
      folders: folders as DriveDisplayRow[],
      files: files as DriveDisplayRow[],
    };
  });

  const isGroupedShared = () =>
    display.isSharedTab() &&
    display.shareScope() === 'all' &&
    display.sharedGroups().sectioned;

  const partitionedSharedGroups = createMemo(() =>
    display.sharedGroups().groups.map((group) => {
      const { folders, files } = partitionFoldersAndFiles(
        group.items.map((row) => ({ ...row, type: row.entity.type }))
      );
      return {
        ...group,
        folders: folders as DriveDisplayRow[],
        files: files as DriveDisplayRow[],
      };
    })
  );

  // Flat ordered sequence matching visual order for 2D keyboard navigation.
  const visualRows = createMemo(() => {
    if (isGroupedShared()) {
      return partitionedSharedGroups().flatMap((group) =>
        isGroupExpanded(`shared:${group.bucket}`)
          ? [...group.folders, ...group.files]
          : []
      );
    }
    return [...splitBands().folders, ...splitBands().files];
  });

  // Each card grid as laid out, in the order `visualRows` follows, so Up and
  // Down land on the card directly above or below at every width.
  const layoutBands = (): GridBand[] =>
    Array.from(
      containerRef()?.querySelectorAll('[data-drive-card-grid]') ?? [],
      (grid) => ({
        count: grid.querySelectorAll('[data-drive-card-id]').length,
        columns: getComputedStyle(grid).gridTemplateColumns.split(' ').length,
      })
    );

  onCleanup(
    registerSelection({
      entities: selectedRowEntities,
      clear: clearSelection,
    })
  );

  const toggleSelect = (id: string, shiftKey: boolean) => {
    const from = focusedId();
    if (shiftKey && from && browse.selectRange(from, id)) return;
    browse.toggleSelected(id);
  };

  // Right-click menu over the same actions as List, built on a lightweight
  // controller over the cards in visual order.
  const actionState = toEntityActionListState({
    controller: createListController<DriveDisplayRow>({
      items: visualRows,
      getKey: (row) => row.id,
      onActivate: ({ item }) => actions.openEntity(item.entity),
    }),
    getEntity: (row) => row.entity,
    onFocus: () => containerRef()?.focus(),
  });
  const actionContext = () =>
    resolveEntityActionViewContext({
      activeListView: 'documents',
      activeTab: 'all',
    });

  const withContextMenu = (
    row: Accessor<DriveDisplayRow>,
    card: JSX.Element
  ) => (
    <Show when={!isOptimisticFolderId(row().id)} fallback={card}>
      <SoupEntityContextMenu
        as="div"
        class="grid min-w-0"
        entity={row().entity}
        list={actionState}
        selectedEntities={() =>
          browse.isSelected(row().id) ? selectedRowEntities() : [row().entity]
        }
        viewContext={actionContext()}
        viewedProjectId={state.projectId()}
        extraItems={(() => {
          const entity = row().entity;
          if (entity.type !== 'project' || !entity.initiativeId)
            return undefined;
          const initId = entity.initiativeId;
          return (
            <>
              <Show when={host.openInProjects}>
                <MenuItem
                  text={t('drive.openInProjects')}
                  icon={ArrowSquareOutIcon}
                  onClick={() => host.openInProjects?.(initId)}
                />
              </Show>
              <Show when={host.canMutateEntity(entity) && host.deleteProject}>
                <MenuItem
                  text={t('drive.deleteProject')}
                  icon={TrashIcon}
                  class="text-failure-ink data-highlighted:text-failure-ink"
                  onClick={() =>
                    fireAndForget(
                      host.deleteProject!(initId, entity.name),
                      'drive-grid-context-delete-project'
                    )
                  }
                />
              </Show>
            </>
          );
        })()}
        onOpenChange={(open) => {
          if (open) browse.focus(row().id);
        }}
      >
        <KeepTextFieldMenu>{card}</KeepTextFieldMenu>
      </SoupEntityContextMenu>
    </Show>
  );

  const renderFolderCard = (row: Accessor<DriveDisplayRow>) =>
    withContextMenu(
      row,
      <FolderGridCard
        row={row()}
        focused={browse.keyboardNav() && focusedId() === row().id}
        selected={browse.isSelected(row().id)}
        hasAnySelection={browse.hasSelection()}
        selectedEntities={selectedRowEntities}
        onClearSelection={clearSelection}
        splitId={panel.handle.id}
        createDropTarget={createDropTarget}
        onFocus={() => browse.focus(row().id)}
        onToggleSelect={(shift) => toggleSelect(row().id, shift)}
        onActivate={(event) => actions.openEntity(row().entity, event)}
      />
    );

  const renderFileCard = (row: Accessor<DriveDisplayRow>) =>
    withContextMenu(
      row,
      <FileGridCard
        row={row()}
        focused={browse.keyboardNav() && focusedId() === row().id}
        selected={browse.isSelected(row().id)}
        selectedEntities={selectedRowEntities}
        onClearSelection={clearSelection}
        splitId={panel.handle.id}
        onFocus={() => browse.focus(row().id)}
        onToggleSelect={(shift) => toggleSelect(row().id, shift)}
        onActivate={(event) => actions.openEntity(row().entity, event)}
      />
    );

  const navigateUpOneLevel = () => {
    const activeId = state.projectId();
    if (!activeId) return false;
    const ancestors = folderAncestors(sidebar.folders(), activeId);
    const parent =
      ancestors.length > 1 ? ancestors[ancestors.length - 2] : undefined;
    if (parent) state.selectFolder(parent.id);
    else state.selectTab('owned');
    return true;
  };

  const handleGlobalGridShortcut = (event: KeyboardEvent): boolean => {
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if (mod && key === 'z' && !event.shiftKey) {
      event.preventDefault();
      fireAndForget(host.undoLatestWithToast(), 'drive-grid-undo');
      return true;
    }
    if (mod && key === 'a') {
      event.preventDefault();
      browse.selectAll();
      return true;
    }
    if (mod && event.shiftKey && key === 'n') {
      event.preventDefault();
      props.onStartInlineFolder();
      return true;
    }
    if (mod && event.key === 'ArrowUp') {
      if (navigateUpOneLevel()) event.preventDefault();
      return true;
    }
    if (event.key === 'Escape') {
      if (browse.hasSelection()) {
        event.preventDefault();
        clearSelection();
      }
      return true;
    }
    return false;
  };

  const handleGridItemShortcut = (
    event: KeyboardEvent,
    focusedRow: DriveDisplayRow | undefined
  ) => {
    if (!focusedRow) return;
    const nestedControl = (event.target as HTMLElement | null)?.closest(
      'button, a, [role="checkbox"], [role="radio"], [role="menuitem"]'
    );
    if (event.key === 'Enter') {
      if (nestedControl) return;
      event.preventDefault();
      actions.openEntity(
        focusedRow.entity,
        undefined,
        undefined,
        event.shiftKey
      );
      return;
    }
    if (event.key === 'F2' && host.canMutateEntity(focusedRow.entity)) {
      event.preventDefault();
      inlineEdit.startRename({
        id: focusedRow.id,
        name: focusedRow.entity.name,
        isFolder: focusedRow.isFolder,
        surface: 'grid',
      });
      return;
    }
    if (event.key === 'Backspace' || event.key === 'Delete') {
      const targets =
        selectedRowEntities().length > 0
          ? selectedRowEntities()
          : [focusedRow.entity];
      const mutable = targets.filter((entity) => host.canMutateEntity(entity));
      if (mutable.length === 0) return;
      event.preventDefault();
      clearSelection();
      fireAndForget(host.trashEntitiesWithUndo(mutable), 'drive-grid-trash');
    }
  };

  const GRID_DIR_MAP: Record<
    string,
    'left' | 'right' | 'up' | 'down' | 'home' | 'end'
  > = {
    ArrowLeft: 'left',
    ArrowRight: 'right',
    ArrowUp: 'up',
    ArrowDown: 'down',
    Home: 'home',
    End: 'end',
  };

  const handleKeyDown = (event: KeyboardEvent) => {
    if (
      event.defaultPrevented ||
      inlineEdit.isEditing() ||
      isEditableInput(event.target as Element)
    ) {
      return;
    }
    const list = visualRows();
    if (handleGlobalGridShortcut(event) || list.length === 0) return;

    const idx = list.findIndex((row) => row.id === focusedId());
    const moveDir = GRID_DIR_MAP[event.key];
    if (moveDir) {
      event.preventDefault();
      browse.setKeyboardNav(true);
      // Only Up and Down need the layout; the rest step the flat order.
      const nextIndex =
        moveDir === 'up' || moveDir === 'down'
          ? gridBandsNextIndex(idx, layoutBands(), moveDir)
          : gridNextIndex(idx, list.length, 1, moveDir);
      const target = list[nextIndex];
      if (target) {
        browse.focus(target.id);
        containerRef()
          ?.querySelector(`[data-drive-card-id="${CSS.escape(target.id)}"]`)
          ?.scrollIntoView({ block: 'nearest' });
      }
      return;
    }

    handleGridItemShortcut(event, idx >= 0 ? list[idx] : undefined);
  };

  const isCreatingInlineHere = () =>
    inlineEdit.creatingFolder()?.surface === 'grid';

  const dragSelection = {
    entities: () => {
      const selected = selectedRowEntities();
      const focused = visualRows().find(
        (row) => row.id === focusedId()
      )?.entity;
      return selected.length > 0 ? selected : focused ? [focused] : [];
    },
    selected: () => selectedRowEntities(),
    clear: clearSelection,
  };

  const emptyReason = () => {
    if (source.error() && !source.hasData()) return 'error' as const;
    if (display.shareProvenanceFailed()) return 'error' as const;
    if (display.isSearching()) return 'search' as const;
    if (display.hasFilters()) return 'filters' as const;
    if (state.projectId()) return 'folder' as const;
    if (display.isSharedTab()) return 'shared' as const;
    if (display.isRecentTab()) return 'recent' as const;
    return 'my-drive' as const;
  };

  return (
    <EntityDragSelectionContext.Provider value={dragSelection}>
      <div
        ref={setContainerRef}
        role="grid"
        aria-label={t('drive.driveFilesLabel')}
        aria-multiselectable="true"
        tabIndex={0}
        class="relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden outline-none"
        onPointerDown={() => browse.setKeyboardNav(false)}
        onKeyDown={handleKeyDown}
      >
        <Switch>
          <Match
            when={
              (source.isLoading() || display.isAwaitingShareProvenance()) &&
              visualRows().length === 0
            }
          >
            <FileCardsSkeleton />
          </Match>
          <Match when={visualRows().length === 0 && !isCreatingInlineHere()}>
            <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3">
              <DriveRedesignEmptyState
                reason={emptyReason()}
                isInFolder={Boolean(state.projectId())}
                onCreateDocument={() => host.createNewItem('md')}
                onCreateFolder={props.onStartInlineFolder}
                onClearFilters={state.clearFilters}
                onClearSearch={() => state.setSearch('')}
                onSearchAllDrive={() => state.searchAllDrive()}
                onBackToDrive={() => state.selectTab('owned')}
                onRetry={() =>
                  fireAndForget(
                    (async () => {
                      try {
                        display.refreshShareProvenance();
                        await source.refresh();
                      } catch {
                        toast.failure(t('drive.loadFailed'));
                      }
                    })(),
                    'drive-grid-retry'
                  )
                }
              />
              <Show when={source.hasMore() && !source.isLoadingMore()}>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    fireAndForget(source.loadMore(), 'drive-grid-empty-more')
                  }
                >
                  {t('drive.loadMore')}
                </Button>
              </Show>
              <Show
                when={!source.error() ? source.sharedSections?.() : undefined}
              >
                {(sections) => <DriveSectionsLoadMore sections={sections()} />}
              </Show>
            </div>
          </Match>
          <Match when={true}>
            <div
              ref={setViewportRef}
              class="min-h-0 flex-1 overflow-y-auto overscroll-none p-4"
            >
              <Show
                when={isGroupedShared()}
                fallback={
                  <>
                    {/* Folders Band */}
                    <Show
                      when={
                        splitBands().folders.length > 0 ||
                        isCreatingInlineHere()
                      }
                    >
                      <section class="mb-5">
                        <div class="mb-2 flex items-center justify-between">
                          <h2 class="text-xs font-semibold tracking-wide text-ink-muted uppercase">
                            {t('drive.folders')}
                          </h2>
                          <span class="text-xs tabular-nums text-ink-subtle">
                            {splitBands().folders.length}
                          </span>
                        </div>
                        <div
                          data-drive-card-grid
                          class="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-2"
                        >
                          <Show when={isCreatingInlineHere()}>
                            <ComposerSurface
                              as="div"
                              class="flex h-13 items-center gap-2.5 rounded-xl px-3 ring-2 ring-accent"
                            >
                              <FolderPlusIcon
                                class="size-5 shrink-0 text-accent"
                                aria-hidden="true"
                              />
                              <InlineNameInput
                                initialValue=""
                                isFolder
                                placeholder={t('drive.folderNamePlaceholder')}
                                ariaLabel={t('drive.newFolderInputLabel')}
                                disabled={inlineEdit.isPending()}
                                onCommit={(name) =>
                                  inlineEdit.runCommit(async () => {
                                    return (
                                      (await host.createFolderInline(
                                        name,
                                        inlineEdit.creatingFolder()?.parentId ??
                                          null
                                      )) !== undefined
                                    );
                                  })
                                }
                                onCancel={inlineEdit.cancelCreateFolder}
                              />
                            </ComposerSurface>
                          </Show>
                          <Key each={splitBands().folders} by="id">
                            {(row) => renderFolderCard(row)}
                          </Key>
                        </div>
                      </section>
                    </Show>

                    {/* Files Band */}
                    <Show when={splitBands().files.length > 0}>
                      <section>
                        <Show when={splitBands().folders.length > 0}>
                          <div class="mb-2 flex items-center justify-between">
                            <h2 class="text-xs font-semibold tracking-wide text-ink-muted uppercase">
                              {t('drive.filesSection')}
                            </h2>
                            <span class="text-xs tabular-nums text-ink-subtle">
                              {splitBands().files.length}
                            </span>
                          </div>
                        </Show>
                        <div
                          data-drive-card-grid
                          class="grid grid-cols-[repeat(auto-fill,minmax(216px,1fr))] gap-2.5"
                        >
                          <Key each={splitBands().files} by="id">
                            {(row) => (
                              <Show
                                when={row().isFolder}
                                fallback={renderFileCard(row)}
                              >
                                {renderFolderCard(row)}
                              </Show>
                            )}
                          </Key>
                        </div>
                      </section>
                    </Show>
                  </>
                }
              >
                <For each={display.sharedBuckets()}>
                  {(bucket) => {
                    const groupKey = `shared:${bucket}`;
                    const empty = {
                      items: [] as DriveDisplayRow[],
                      folders: [] as DriveDisplayRow[],
                      files: [] as DriveDisplayRow[],
                      section: undefined,
                    };
                    const group = () =>
                      partitionedSharedGroups().find(
                        (entry) => entry.bucket === bucket
                      ) ?? empty;
                    const title = () =>
                      bucket === 'direct'
                        ? t('drive.sharedSectionDirectTitle')
                        : bucket === 'team_or_channel'
                          ? t('drive.sharedSectionTeamOrChannelTitle')
                          : t('drive.sharedSectionPendingTitle');
                    return (
                      <section
                        class="mb-5"
                        aria-label={title()}
                        data-drive-shared-grid-section={bucket}
                      >
                        <DriveGroupHeader
                          title={title()}
                          count={group().items.length}
                          icon={
                            bucket === 'direct' ? (
                              <UserIcon class="size-3.5" aria-hidden="true" />
                            ) : (
                              <UsersThreeIcon
                                class="size-3.5"
                                aria-hidden="true"
                              />
                            )
                          }
                          expanded={isGroupExpanded(groupKey)}
                          onToggle={() => browse.toggleGroup(groupKey)}
                          flush
                          class="mb-2.5"
                        />
                        <Show when={isGroupExpanded(groupKey)}>
                          <Show when={group().folders.length > 0}>
                            <div
                              data-drive-card-grid
                              class="mb-2.5 grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-2"
                            >
                              <Key each={group().folders} by="id">
                                {(row) => renderFolderCard(row)}
                              </Key>
                            </div>
                          </Show>
                          <Show when={group().files.length > 0}>
                            <div
                              data-drive-card-grid
                              class="grid grid-cols-[repeat(auto-fill,minmax(216px,1fr))] gap-2.5"
                            >
                              <Key each={group().files} by="id">
                                {(row) => renderFileCard(row)}
                              </Key>
                            </div>
                          </Show>
                          <Show when={group().section}>
                            {(paged) => (
                              <DriveSectionLoadMore
                                section={title()}
                                hasMore={paged().hasMore()}
                                failed={paged().failed()}
                                loading={
                                  paged().isLoadingMore() ||
                                  (group().items.length === 0 &&
                                    paged().isLoading())
                                }
                                onLoadMore={() =>
                                  fireAndForget(
                                    paged().loadMore(),
                                    'drive-grid-section-load-more'
                                  )
                                }
                              />
                            )}
                          </Show>
                        </Show>
                      </section>
                    );
                  }}
                </For>
              </Show>

              <Show when={!display.pagesBySection() && source.isLoadingMore()}>
                <DriveLoadingMoreRows />
              </Show>
              <Show
                when={
                  !display.pagesBySection() &&
                  source.hasMore() &&
                  !source.isLoadingMore()
                }
              >
                <div class="flex justify-center py-5">
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() =>
                      fireAndForget(source.loadMore(), 'drive-grid-load-more')
                    }
                  >
                    {t('drive.loadMore')}
                  </Button>
                </div>
              </Show>
              <div class="h-16" aria-hidden="true" />
            </div>
          </Match>
        </Switch>

        <DriveSelectionToolbar
          selected={selectedRowEntities()}
          canTrash={selectedRowEntities().some((entity) =>
            host.canMutateEntity(entity)
          )}
          allStarred={
            selectedRowEntities().length > 0 &&
            selectedRowEntities().every((entity) => host.isStarred(entity))
          }
          onClear={clearSelection}
          onMove={() => host.openMoveDialog(selectedRowEntities())}
          onToggleStar={() =>
            fireAndForget(
              host.toggleStarEntities(selectedRowEntities()),
              'drive-grid-bulk-star'
            )
          }
          onShare={() => host.shareEntities(selectedRowEntities())}
          onDuplicate={() =>
            fireAndForget(
              host.duplicateEntities(selectedRowEntities()),
              'drive-grid-bulk-dup'
            )
          }
          onTrash={() => {
            const targets = selectedRowEntities();
            clearSelection();
            fireAndForget(
              host.trashEntitiesWithUndo(targets),
              'drive-grid-bulk-trash'
            );
          }}
        />
      </div>
    </EntityDragSelectionContext.Provider>
  );
}
