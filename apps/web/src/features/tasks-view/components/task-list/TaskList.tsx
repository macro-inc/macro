import { type ListActivation, useListInteractions } from '@app/components/list';
import { createRowPresence } from '@app/components/list/create-row-presence';
import { ListViewport } from '@app/components/list/ListViewport';
import {
  resolveEntityActionViewContext,
  toEntityActionListState,
  useEntityActionHotkeys,
} from '@app/features/next-soup/actions';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import {
  MaybeSoupEntityActionDrawerManager,
  SoupEntityContextMenu,
} from '@app/features/soup';
import { DEBUG_SETTING_KEYS, useDebugSetting } from '@app/lib/debugSettings';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import {
  addUnique,
  removeValue,
  toggleValue,
} from '@app/lib/signals/store-array-updaters';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { SwipableRowProvider } from '@components/app/mobile/SwipableRow';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { HotkeyTags } from '@core/hotkey/constants';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import EmptyStateTasksGraphic from '@design/empty-state-tasks.svg';
import {
  type EntityData,
  EntitySelectionToolbar,
  getTaskStatus,
  ListLayoutProvider,
  type TaskEntityWithProperties,
} from '@entity';
import { soupPropertyToProperty } from '@entity/extractors-property';
import { TaskReferenceLookupContext } from '@entity/extractors-property/task-reference-lookup';
import CheckIcon from '@icon/system/regular/check.svg';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { isCompletedStatus } from '@property/utils/task-status';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { Button, EmptyStatePanel } from '@ui';
import deepEqual from 'fast-deep-equal';
import {
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  Match,
  on,
  onCleanup,
  type Setter,
  Show,
  Switch,
} from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import { isTaskListColumn, type TaskListColumn } from '../../core/task-columns';
import {
  isTaskTreeCollapsed,
  setTaskTreeExpanded,
} from '../../core/task-tree-expansion';
import {
  createTasksListEntryStorage,
  DEFAULT_TASKS_LIST_STATE,
  type TasksListStateSnapshot,
} from '../../persistence';
import type { TasksDataSourceItem } from '../../queries/use-tasks-query';
import {
  type TasksListActivationMetadata,
  useTasksView,
} from '../../tasks-view-context';
import { TaskGroupHeader } from './TaskGroupHeader';
import { TaskListContinuationRow } from './TaskListContinuationRow';
import { TaskListEntity } from './TaskListEntity';
import { TaskListHeader } from './TaskListHeader';
import { taskColumnWidthVariables } from './task-grid-template';
import { useTaskParentDrop } from './task-parent-drop';
import { type TaskTreeLines, TaskTreeLinesContext } from './task-tree-lines';
import './task-list.css';
import { ProjectAssignmentDialog } from '@app/features/projects/projects';
import { treeRowRails } from '@app/util/tree';
import { fireAndForget } from '@core/util/fireAndForget';
import { TaskRowsSkeleton } from '../../tasks-skeleton';

/** Marks a disclosure key as a task's subtasks; any other key is a group. */
const TASK_DISCLOSURE_PREFIX = 'task:';
const disclosedTaskId = (key: string) =>
  key.startsWith(TASK_DISCLOSURE_PREFIX)
    ? key.slice(TASK_DISCLOSURE_PREFIX.length)
    : undefined;

const getStatusProperty = (task: TaskEntityWithProperties) => {
  const status = task.properties?.find(
    (property) => property.definition.id === SYSTEM_PROPERTY_IDS.STATUS
  );
  if (!status) return undefined;
  try {
    return soupPropertyToProperty(status);
  } catch {
    return undefined;
  }
};

export type TaskListProps = {
  /** The focusable list root, for callers that hand keyboard focus back. */
  ref?: (element: HTMLDivElement) => void;
  /** Optional list-state content; defaults remain unchanged for other callers. */
  emptyContent?: JSX.Element;
  loadingContent?: JSX.Element;
  errorContent?: JSX.Element;
  referencePropertyIds?: readonly string[];
  /** Pinned above the rows, such as the main Tasks list's tutorial row. */
  listStart?: JSX.Element;
  /** Compose rows in a host page without introducing a nested scroller. */
  scrollContainer?: HTMLDivElement;
  scrollStart?: number;
  stickyInset?: number;
};

/**
 * Reports whether its scroller is scrolled sideways: it is a 1px mark at the
 * rows' left edge, and has then left the scroller. It goes in the list's
 * pinned slot, so a scroll down never moves it and no scroll listener runs.
 * It reports `false` when it goes away.
 */
function SidewaysScrollMarker(props: {
  scroller: HTMLElement | undefined;
  onChange: (scrolled: boolean) => void;
}) {
  let mark!: HTMLDivElement;
  createEffect(() => {
    const root = props.scroller;
    if (!root) return;
    const report = props.onChange;
    const observer = new IntersectionObserver(
      (entries) =>
        report(entries[entries.length - 1]?.isIntersecting === false),
      { root }
    );
    observer.observe(mark);
    onCleanup(() => {
      observer.disconnect();
      report(false);
    });
  });
  return (
    <div
      ref={mark}
      aria-hidden="true"
      class="pointer-events-none absolute left-0 top-0 size-px"
    />
  );
}

/** A control in the header row: its column, and which of its controls it is. */
type HeaderControl = { element: Element; column: string; index: number };

const HEADER_CELLS = '[role="columnheader"][data-column]';
const HEADER_CONTROLS = 'button, [tabindex]';

function focusedControlOfHeader(list: HTMLElement): HeaderControl | undefined {
  const element = document.activeElement;
  const cell = element?.closest(HEADER_CELLS);
  const column = cell?.getAttribute('data-column');
  if (!element || !cell || !column || !list.contains(cell)) return undefined;
  const controls = [...cell.querySelectorAll(HEADER_CONTROLS)];
  return { element, column, index: controls.indexOf(element) };
}

function focusHeaderControl(list: HTMLElement, control: HeaderControl) {
  const cell = [...list.querySelectorAll(HEADER_CELLS)].find(
    (header) => header.getAttribute('data-column') === control.column
  );
  const controls = cell?.querySelectorAll<HTMLElement>(HEADER_CONTROLS);
  controls?.[control.index]?.focus();
}

export function TaskList(props: TaskListProps) {
  const panel = useSplitPanelOrThrow();
  const notificationSource = useGlobalNotificationSource();
  const {
    state,
    calendar,
    showTaskProject,
    columns: chosenColumns,
    setState,
    source,
    list,
    registerListActivationHandler,
    openTask,
    scopeKey,
    filterByTag,
    filterByAssignee,
    filterByProject,
  } = useTasksView();
  const listId = createUniqueId();
  /**
   * A row's element id. The key alone repeats in another split's Tasks,
   * where `aria-activedescendant` would name that split's row.
   */
  const rowElementId = (key: string) => `${listId}-${key}`;
  const focusedRowElementId = () => {
    const key = list.focus.key();
    return key ? rowElementId(key) : undefined;
  };
  const forceEmptyState = useDebugSetting(
    DEBUG_SETTING_KEYS.FORCE_EMPTY_STATES
  );
  const isGroupExpanded = (groupId: string) =>
    !state.collapsedGroupIds.includes(groupId);
  const setGroupExpanded = (groupId: string, expanded: boolean) => {
    presence.arm();
    setState(
      'collapsedGroupIds',
      expanded ? removeValue(groupId) : addUnique(groupId)
    );
  };
  const toggleGroup = (groupId: string) => {
    presence.arm();
    setState('collapsedGroupIds', toggleValue(groupId));
  };
  /** A task row's place in the tree layout; none in the other layouts. */
  const treeMeta = (rowId: string) => source.treeMeta?.(rowId);
  /** Each task's depth in the tree, for the tasks whose rows show. */
  const taskDepths = createMemo(() => {
    const depths = new Map<string, number>();
    for (const row of source.items()) {
      if (row.kind !== 'entity') continue;
      const depth = treeMeta(row.id)?.depth;
      if (depth !== undefined) depths.set(row.entity.id, depth);
    }
    return depths;
  });
  /** The task whose branch the pointer lights (`TaskTreeLines`). */
  const [hoveredTreeLine, setHoveredTreeLine] = createSignal<string>();
  const isTaskExpanded = (taskId: string) =>
    !isTaskTreeCollapsed(state, taskId, taskDepths().get(taskId) ?? 0);
  const setTaskExpanded = (taskId: string, expanded: boolean) => {
    presence.arm();
    if (!expanded) moveFocusOutOfBranch(taskId);
    setTaskTreeExpanded(setState, taskId, expanded);
  };
  /**
   * The rows under a task that closes leave the list. The list focus, which
   * the pointer moves too, goes from one of them to the task's own row: the
   * nearest ancestor that stays. A lit thread line goes out. Every way of
   * closing comes here: the thread lines and the keys.
   */
  const moveFocusOutOfBranch = (taskId: string) => {
    setHoveredTreeLine(undefined);
    const focusedId = list.focus.result()?.item.id;
    if (focusedId === undefined) return;
    if (!treeMeta(focusedId)?.ancestorIds.includes(taskId)) return;
    const ownRow = source
      .items()
      .find((row) => row.kind === 'entity' && row.entity.id === taskId);
    if (ownRow) list.focus.set(ownRow.id, { reason: 'programmatic' });
  };
  // Only the tree layout provides this.
  const parentDrop = useTaskParentDrop();
  /**
   * The rows that show. While a task is dragged in the tree layout,
   * they hold a ghost row where each task that a drop moves will show.
   */
  const shownRows = () => parentDrop?.rows() ?? source.items();
  /**
   * The rows the list draws: `shownRows` and the rows a close is taking
   * away, which shrink before they leave. Opening and closing a group or a
   * task moves its rows as `CollapseTransition` moves a section.
   */
  const presence = createRowPresence({
    items: shownRows,
    key: (row) => row.id,
  });
  const drawnRows = presence.rows;
  const treeDepth = (rowId: string) =>
    parentDrop?.ghost(rowId)?.depth ?? treeMeta(rowId)?.depth;
  /** Whether the task's subtasks show; undefined for a task without any. */
  const treeExpanded = (rowId: string | undefined, taskId: string) =>
    rowId !== undefined && treeMeta(rowId)?.childCount
      ? isTaskExpanded(taskId)
      : undefined;
  /** In the tree layout, the thread lines of each task row that shows, by row ID. */
  const treeRailsByRowId = createMemo(() => {
    const taskRows = drawnRows().flatMap((row) => {
      const depth = treeDepth(row.id);
      return depth === undefined ? [] : [{ id: row.id, depth }];
    });
    const rails = treeRowRails(taskRows);
    return new Map(taskRows.map((row, index) => [row.id, rails[index]]));
  });
  // A subtask whose parent is not a row of its group names the parent instead.
  const detachedParentReferenceIds = createMemo(() => {
    const ids = props.referencePropertyIds ?? [];
    return ids.includes(SYSTEM_PROPERTY_IDS.PARENT_TASK)
      ? ids
      : [...ids, SYSTEM_PROPERTY_IDS.PARENT_TASK];
  });

  function openEntity(
    entity: EntityData,
    options: {
      openInNewSplit?: boolean;
      mergeHistory?: boolean;
    } = {}
  ) {
    markRowNotificationsSeenOnOpen(entity, notificationSource);
    fireAndForget(
      openEntityInSplitFromUnifiedList(entity, {
        splitHandle: panel.handle,
        referredFrom: 'tasks',
        ...options,
      }),
      'open-entity-in-split'
    );
  }

  function onActivate({
    item,
    metadata,
  }: ListActivation<TasksDataSourceItem, TasksListActivationMetadata>) {
    if (item.kind === 'group-header') {
      toggleGroup(item.groupId);

      return;
    }

    if (item.kind !== 'entity') return;

    const sourceRow = source
      .items()
      .find((row) => row.kind === 'entity' && row.id === item.id);

    if (sourceRow?.kind !== 'entity') return;

    const newSplit =
      metadata?.newSplit === true || metadata?.event?.shiftKey === true;

    if (
      !newSplit &&
      openTask(
        { id: sourceRow.entity.id, fallbackName: sourceRow.entity.name },
        { event: metadata?.event }
      )
    )
      return;

    openEntity(sourceRow.entity, { openInNewSplit: newSplit });
  }

  registerListActivationHandler(onActivate);

  const entityActionViewContext = () =>
    resolveEntityActionViewContext({
      activeListView: panel.handle.content().id,
      activeTab: state.tab,
    });
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  const [timestampHeaderWidth, setTimestampHeaderWidth] =
    createSignal<number>();
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();

  let scrollOffset = DEFAULT_TASKS_LIST_STATE.scrollOffset;
  const readListState = (): TasksListStateSnapshot => ({
    focusKey: list.focus.requestedKey(),
    scrollOffset: virtualizer()?.scrollOffset ?? scrollOffset,
  });

  const applyListState: Setter<TasksListStateSnapshot> = (next) => {
    const current = readListState();
    const value = typeof next === 'function' ? next(current) : next;

    // The view-owned controller survives inline detail navigation. Restore
    // persisted focus only on a cold mount that has no live focus to preserve.
    if (current.focusKey === undefined && value.focusKey !== undefined) {
      list.focus.restore(value.focusKey, { reason: 'restore' });
    }

    scrollOffset = value.scrollOffset;
    if (value.scrollOffset !== current.scrollOffset) {
      virtualizer()?.scrollTo(value.scrollOffset);
    }

    return value;
  };
  const [, setPersistedListState] = makePersistedState(
    [readListState, applyListState],
    { storages: createTasksListEntryStorage(panel.handle, scopeKey) }
  );

  const visibleRows = source.items;
  // The columns to draw, resolved once for the header and every row. A
  // column keeps its object while nothing about it changes, and the list
  // its array, so a new width redraws no row and one more column builds
  // only that column's cells.
  const columns = createMemo<readonly TaskListColumn[]>((drawn) => {
    const next = chosenColumns
      .shown()
      .flatMap(({ spec }) => (isTaskListColumn(spec) ? [spec] : []))
      .map(
        (column) =>
          drawn.find(
            (kept) => kept.id === column.id && deepEqual(kept, column)
          ) ?? column
      );
    const unchanged =
      next.length === drawn.length &&
      next.every((column, index) => column === drawn[index]);
    return unchanged ? drawn : next;
  }, []);
  // Table mode: a person chose the columns, or is dragging a width. Each
  // column then has the width the root sets below, at every list width.
  // Phone rows have no columns.
  const startDateEnabled = useStartDateEnabled();
  const tableMode = createMemo(
    () =>
      !isMobile() &&
      (chosenColumns.modified() ||
        chosenColumns.titleWidth() !== undefined ||
        chosenColumns.shown().some((column) => column.sized))
  );
  // The checkbox and the title come before the columns.
  const columnCount = () => columns().length + 2;
  const headerWidthChange = { timestamp: setTimestampHeaderWidth };
  /** What the list shows under its header. */
  const body = createMemo(() => {
    if (forceEmptyState()) return 'empty';
    if (source.isLoading()) return 'loading';
    if (source.error()) return 'error';
    return visibleRows().length === 0 ? 'empty' : 'rows';
  });
  // A list with a stored layout scrolls sideways once its columns don't
  // fit. A width preview on an unmodified list does not: the header would
  // move mid-drag. A host's scroller is a phone's, which has no columns.
  const scrollsSideways = () =>
    tableMode() && chosenColumns.modified() && !props.scrollContainer;
  const header = () => (
    <TaskListHeader
      columns={columns()}
      tableMode={tableMode()}
      onColumnWidthChange={headerWidthChange}
    />
  );
  const desktop = () => !isMobile() && !isTouchDevice();
  // One scroll moves the header with the rows, so the desktop header is then
  // inside the scroller, pinned above the rows.
  const pinsHeader = () => desktop() && scrollsSideways() && body() === 'rows';
  // A key press in the header that stores the first layout (a resize, a
  // column move) gets a new header in the new place, and the focused control
  // leaves the page with the old one: the new header's control takes the
  // focus. The computation runs before the old header is removed, the effect
  // after the new one is in place.
  let focusedHeaderControl: HeaderControl | undefined;
  createComputed(
    on(
      pinsHeader,
      () => {
        focusedHeaderControl = grid()
          ? focusedControlOfHeader(grid()!)
          : undefined;
      },
      { defer: true }
    )
  );
  createEffect(
    on(
      pinsHeader,
      () => {
        const control = focusedHeaderControl;
        focusedHeaderControl = undefined;
        if (control && !control.element.isConnected)
          focusHeaderControl(grid()!, control);
      },
      { defer: true }
    )
  );
  // The pinned title shows an edge once the list is scrolled sideways.
  const [scrolledSideways, setScrolledSideways] = createSignal(false);
  // The fade masks the scroller's top edge, where a pinned header sits.
  createScrollTopFade(() =>
    state.groupBy === 'none' && !pinsHeader() ? viewport() : undefined
  );
  const [assigningProjectTasks, setAssigningProjectTasks] =
    createSignal<string[]>();
  // The loaded tasks by id. A parent task's pill also draws its status from
  // here (`TaskReferenceLookupContext`).
  const tasksById = createMemo(() => {
    const tasks = new Map<string, TaskEntityWithProperties>();
    for (const row of visibleRows()) {
      if (row.kind === 'entity') tasks.set(row.entity.id, row.entity);
    }
    return tasks;
  });
  const saveProperties = useBulkSaveEntityPropertiesMutation();
  const canCompleteTask = (taskId: string) => {
    const task = tasksById().get(taskId);
    if (!task || saveProperties.isPending) return false;
    return (
      !isCompletedStatus(getTaskStatus(task)) &&
      getStatusProperty(task) !== undefined
    );
  };
  const completeTask = (taskId: string) => {
    const task = tasksById().get(taskId);
    if (!task) return;
    const property = getStatusProperty(task);
    if (!property) return;
    saveProperties.mutate({
      properties: [
        {
          entityId: task.id,
          entityType: EntityType.TASK,
          property,
          apiValues: {
            valueType: 'SELECT_STRING',
            values: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
          },
        },
      ],
    });
  };

  const selectedTasks = createMemo(() =>
    list.selection
      .items()
      .flatMap((row) => (row.kind === 'entity' ? [row.entity] : []))
  );

  const focusedTask = () => {
    const row = list.focus.result()?.item;
    return row?.kind === 'entity' ? row.entity : undefined;
  };

  const restoreListFocus = () => grid()?.focus();

  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => (row.kind === 'entity' ? row.entity : undefined),
    onFocus: (target) => {
      if (target) {
        virtualizer()?.scrollToIndex(target.index, { align: 'nearest' });
      }

      grid()?.focus();
    },
    restoreFocus: restoreListFocus,
  });

  const listInteractions = useListInteractions({
    controller: list,
    scopeId: panel.splitHotkeyScope,
    scrollHandle: virtualizer,
    enabled: panel.isPanelActive,
    element: grid,
    navigation: {
      // Hold focus at a group's last loaded task until its next page arrives;
      // a failed page lets focus continue into the next group.
      onBeforeMove: ({ direction, current }) => {
        if (direction !== 1 || !current) return true;
        const next = list.items.at(current.index + 1);
        return (
          next?.kind !== 'load-more' ||
          next.groupId === undefined ||
          Boolean(source.groupError?.(next.groupId))
        );
      },
      onNavigate: (event) => {
        if (event.kind !== 'move' || event.direction !== 1) return;
        if (source.isLoadingMore() || !source.hasMore()) {
          return;
        }

        const distanceFromEnd = event.result
          ? list.items.count() - event.result.index - 1
          : 0;
        if (distanceFromEnd > 3) return;

        fireAndForget(source.loadMore(), 'tasks-view');
      },
    },
    activation: {
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
      alternateDescription: t('entityActions.openInNewSplit'),
    },
    disclosure: {
      isHeader: (row) => row.kind === 'group-header',
      // In the tree layout a key that can change a task's subtasks does that;
      // every other key goes to the row's group, as in the other layouts.
      getKey: (row, expanding) => {
        if (row.kind === 'section-header') return undefined;
        if (
          row.kind === 'entity' &&
          treeMeta(row.id)?.childCount &&
          isTaskExpanded(row.entity.id) !== expanding
        ) {
          return `${TASK_DISCLOSURE_PREFIX}${row.entity.id}`;
        }
        return row.groupId;
      },
      isExpanded: (key) => {
        const taskId = disclosedTaskId(key);
        return taskId === undefined
          ? isGroupExpanded(key)
          : isTaskExpanded(taskId);
      },
      setExpanded: (key, expanded) => {
        const taskId = disclosedTaskId(key);
        if (taskId === undefined) setGroupExpanded(key, expanded);
        else setTaskExpanded(taskId, expanded);
      },
      // A collapsed group hands focus to its header; a task keeps it.
      getFocusKey: (key, row) =>
        disclosedTaskId(key) === undefined
          ? visibleRows().find(
              (header) =>
                header.kind === 'group-header' && header.groupId === key
            )?.id
          : row.id,
    },
  });

  useEntityActionHotkeys({
    scopeId: panel.splitHotkeyScope,
    list: actionState,
    selectedEntities: selectedTasks,
    focusedEntity: focusedTask,
    restoreFocus: restoreListFocus,
    viewContext: entityActionViewContext,
    splitHandle: panel.handle,
    condition: panel.isPanelActive,
  });

  registerHotkey({
    scopeId: panel.splitHotkeyScope,
    description: () => t('entityActions.addToProject'),
    tags: [HotkeyTags.SelectionModification],
    condition: () => panel.isPanelActive() && selectedTasks().length > 0,
    keyDownHandler: () => {
      const ids = selectedTasks().map((task) => task.id);
      if (!ids.length) return false;
      setAssigningProjectTasks(ids);
      return true;
    },
  });

  let restoredScroll = false;
  function registerVirtualizer(handle?: VirtualizerHandle) {
    setVirtualizer(handle);
    if (!handle || restoredScroll) return;

    handle.scrollTo(scrollOffset);
    restoredScroll = true;
  }

  createEffect(() => {
    const scroller = props.scrollContainer;
    if (scroller) setViewport(scroller);
  });

  let activeTab = state.tab;
  createEffect(() => {
    const nextTab = state.tab;
    if (nextTab === activeTab) return;

    activeTab = nextTab;
    listInteractions.selection.clear();
    list.focus.clear({ reason: 'programmatic' });
    setPersistedListState((current) => ({ ...current, scrollOffset: 0 }));
  });

  createEffect(() => {
    visibleRows();
    if (source.isLoading()) return;
    if (list.focus.result()) return;

    const restored = list.focus.restore(list.focus.requestedKey(), {
      retainUnavailable: false,
    });
    if (restored) return;
    if (isTouchDevice()) return;

    list.focus.first({
      isNavigable: (row) => row.kind === 'entity',
      reason: 'restore',
    });
  });

  // A group's next page can arrive after the reader scrolled past that group,
  // inserting rows above the viewport. Keep the first visible row in place.
  let scrollAnchor: { id: string; offset: number } | undefined;
  function recordScrollAnchor() {
    const handle = virtualizer();
    if (!handle || handle.scrollOffset <= 0) {
      scrollAnchor = undefined;
      return;
    }
    const index = handle.findItemIndex(handle.scrollOffset);
    const row = drawnRows()[index];
    scrollAnchor = row && {
      id: row.id,
      offset: handle.scrollOffset - handle.getItemOffset(index),
    };
  }
  createEffect(
    on(
      drawnRows,
      (rows) => {
        const handle = virtualizer();
        const anchor = scrollAnchor;
        if (!handle || !anchor) return;
        const index = rows.findIndex((row) => row.id === anchor.id);
        if (index < 0) return;
        const offset = handle.getItemOffset(index) + anchor.offset;
        if (Math.abs(offset - handle.scrollOffset) >= 1)
          handle.scrollTo(offset);
      },
      { defer: true }
    )
  );

  function checkNearEnd() {
    const handle = virtualizer();
    if (!handle) return;

    if (!source.hasMore()) return;

    const distance =
      handle.scrollSize - handle.scrollOffset - handle.viewportSize;
    if (distance >= 300 || source.isLoadingMore()) return;

    fireAndForget(source.loadMore(), 'tasks-view');
  }

  // The tree's thread lines open and close branches.
  const treeLines: TaskTreeLines = {
    hovered: hoveredTreeLine,
    setHovered: setHoveredTreeLine,
    toggle: (taskId) => setTaskExpanded(taskId, !isTaskExpanded(taskId)),
  };

  const view = () => (
    <MaybeSoupEntityActionDrawerManager>
      <div
        ref={(element: HTMLDivElement) => {
          setGrid(element);
          props.ref?.(element);
        }}
        role="grid"
        aria-label={t('nav.tasks')}
        aria-multiselectable="true"
        aria-activedescendant={focusedRowElementId()}
        tabIndex={0}
        class="soup-list @container/u-list relative flex min-h-0 min-w-0 flex-col pb-2 pt-1 touch:pb-0 touch:pt-0 outline-none"
        classList={{
          'size-full': !props.scrollContainer,
          'overflow-hidden': !props.scrollContainer,
          'task-list-table': tableMode(),
          // The Due date column's reference width holds a range.
          'task-grid-dates': tableMode() && startDateEnabled(),
          'task-list-sideways': scrollsSideways(),
          'task-list-scrolled': scrolledSideways(),
        }}
        style={{
          '--task-updated-header-width':
            timestampHeaderWidth() === undefined
              ? undefined
              : `${timestampHeaderWidth()}px`,
          ...(tableMode()
            ? taskColumnWidthVariables(
                chosenColumns.shown(),
                chosenColumns.titleWidth()
              )
            : undefined),
        }}
      >
        <Show
          when={
            source.dependencyLoad?.error() &&
            props.referencePropertyIds?.some(
              (id) =>
                id === SYSTEM_PROPERTY_IDS.DEPENDS_ON ||
                id === SYSTEM_PROPERTY_IDS.BLOCKING
            )
          }
        >
          <span role="alert" class="sr-only">
            {t('entityActions.taskDependenciesFailed')}
          </span>
        </Show>
        <div
          class="flex min-h-0 min-w-0 flex-col px-2 @min-[640px]/u-list:px-3 mobile:px-1"
          classList={{
            'size-full': !props.scrollContainer,
            // Table mode renames the root's container, so the wide padding
            // above needs the new name.
            '@min-[640px]/task-list-table:px-3': tableMode(),
          }}
        >
          <ListLayoutProvider ref={grid}>
            <Show when={desktop() && !pinsHeader()}>{header()}</Show>
            <SwipableRowProvider
              container={viewport}
              canSwipeLeft={canCompleteTask}
              canSwipeRight={() => false}
              onSwipeLeft={completeTask}
              triggerBehavior="spring-back"
            >
              <Switch>
                <Match when={body() === 'loading'}>
                  <Show
                    when={props.loadingContent !== undefined}
                    fallback={<TaskRowsSkeleton insideList />}
                  >
                    {props.loadingContent}
                  </Show>
                </Match>

                <Match when={body() === 'error'}>
                  <Show
                    when={props.errorContent !== undefined}
                    fallback={
                      <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 text-sm text-ink-muted">
                        <span>{t('tasksView.loadFailed')}</span>
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() =>
                            fireAndForget(source.refresh(), 'tasks-view')
                          }
                        >
                          {t('tasksView.tryAgain')}
                        </Button>
                      </div>
                    }
                  >
                    {props.errorContent}
                  </Show>
                </Match>

                <Match when={body() === 'empty'}>
                  <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 text-sm text-ink-muted">
                    <Show
                      when={props.emptyContent !== undefined}
                      fallback={
                        <EmptyStatePanel
                          centered
                          graphic={EmptyStateTasksGraphic}
                          graphicClass="size-32"
                          title={
                            state.search.trim()
                              ? t('viewMenus.noTaskSearchResults')
                              : t('viewMenus.noTasksToShow')
                          }
                          description={
                            state.search.trim()
                              ? t('viewMenus.emptyTaskSearch')
                              : t('viewMenus.emptyTaskView')
                          }
                          class={
                            props.scrollContainer
                              ? 'h-auto min-h-72 overflow-visible px-4 py-8 touch:pt-8'
                              : undefined
                          }
                          topSpacerClass={
                            props.scrollContainer ? 'basis-0' : undefined
                          }
                        />
                      }
                    >
                      {props.emptyContent}
                    </Show>
                    <Show when={!forceEmptyState() && source.hasMore()}>
                      <Button
                        variant="secondary"
                        size="sm"
                        loading={source.isLoadingMore()}
                        onClick={() =>
                          fireAndForget(source.loadMore(), 'tasks-view')
                        }
                      >
                        {t('tasksView.searchMoreResults')}
                      </Button>
                    </Show>
                  </div>
                </Match>

                <Match when={body() === 'rows'}>
                  <ListViewport
                    ref={registerVirtualizer}
                    viewportRef={setViewport}
                    items={drawnRows()}
                    rowRef={(element, row) => presence.ref(element, row.id)}
                    isSticky={(row) => row.kind === 'group-header'}
                    focusedIndex={list.focus.index()}
                    scrollContainer={props.scrollContainer}
                    scrollStart={props.scrollStart}
                    stickyInset={props.stickyInset}
                    touchInset={!props.scrollContainer}
                    pinnedStart={
                      <>
                        <Show when={scrollsSideways()}>
                          <SidewaysScrollMarker
                            scroller={viewport()}
                            onChange={setScrolledSideways}
                          />
                        </Show>
                        <Show when={pinsHeader()}>
                          <div class="bg-panel">{header()}</div>
                        </Show>
                      </>
                    }
                    start={
                      <>
                        <Show when={isTouchDevice() && !isMobile()}>
                          {header()}
                        </Show>
                        <div class="task-list-pane-cell">{props.listStart}</div>
                      </>
                    }
                    onScroll={() => {
                      recordScrollAnchor();
                      checkNearEnd();
                    }}
                  >
                    {(row) => (
                      <Switch>
                        <Match
                          when={row.kind === 'group-header' ? row : undefined}
                        >
                          {(group) => (
                            <TaskGroupHeader
                              id={rowElementId(group().id)}
                              row={group()}
                              columnCount={columnCount()}
                              groupBy={state.groupBy}
                              expanded={isGroupExpanded(group().groupId)}
                              focused={list.focus.isFocused(group().id)}
                              onFocus={() =>
                                list.focus.set(group().id, {
                                  reason: 'hover',
                                })
                              }
                              onToggle={() =>
                                list.activate.key(group().id, {
                                  reason: 'pointer',
                                })
                              }
                            />
                          )}
                        </Match>
                        <Match
                          when={
                            row.kind === 'entity' &&
                            parentDrop?.ghost(row.id) !== undefined &&
                            row
                          }
                        >
                          {(ghostRow) => (
                            <TaskListEntity
                              ghost
                              hideContentHits
                              entity={ghostRow().entity}
                              treeDepth={treeDepth(ghostRow().id)}
                              treeRails={treeRailsByRowId().get(ghostRow().id)}
                              treeExpanded={treeExpanded(
                                parentDrop?.ghost(ghostRow().id)?.ofRowId,
                                ghostRow().entity.id
                              )}
                              treeDropLine={parentDrop?.dropLine(ghostRow().id)}
                              flipKey={ghostRow().id}
                              columns={columns()}
                              tableMode={tableMode()}
                              showProject={showTaskProject()}
                              calendar={calendar}
                            />
                          )}
                        </Match>
                        <Match when={row.kind === 'entity' && row}>
                          {(entityRow) => (
                            <SoupEntityContextMenu
                              entity={entityRow().entity}
                              list={actionState}
                              selectedEntities={selectedTasks}
                              viewContext={entityActionViewContext()}
                              onOpenChange={(open) => {
                                if (!open) return;
                                list.focus.set(entityRow().id, {
                                  reason: 'pointer',
                                  force: true,
                                });
                                list.selection.setAnchor(entityRow().id);
                              }}
                            >
                              <TaskListEntity
                                dependencyLoad={source.dependencyLoad}
                                referencePropertyIds={
                                  treeMeta(entityRow().id)?.detachedParentId ===
                                  undefined
                                    ? props.referencePropertyIds
                                    : detachedParentReferenceIds()
                                }
                                treeDepth={treeMeta(entityRow().id)?.depth}
                                treeRails={treeRailsByRowId().get(
                                  entityRow().id
                                )}
                                treeAncestorIds={
                                  treeMeta(entityRow().id)?.ancestorIds
                                }
                                treeExpanded={treeExpanded(
                                  entityRow().id,
                                  entityRow().entity.id
                                )}
                                treeDropLine={parentDrop?.dropLine(
                                  entityRow().id
                                )}
                                flipKey={
                                  parentDrop ? entityRow().id : undefined
                                }
                                columns={columns()}
                                tableMode={tableMode()}
                                showProject={showTaskProject()}
                                calendar={calendar}
                                id={rowElementId(entityRow().id)}
                                rowId={entityRow().id}
                                entity={entityRow().entity}
                                highlighted={list.focus.isFocused(
                                  entityRow().id
                                )}
                                checked={list.selection.isSelected(
                                  entityRow().id
                                )}
                                onFilterByTag={filterByTag}
                                onFilterByAssignee={filterByAssignee}
                                onFilterByProject={filterByProject}
                                onMouseMove={() =>
                                  list.focus.set(entityRow().id, {
                                    reason: 'hover',
                                  })
                                }
                                onClick={(event) => {
                                  if (
                                    event.metaKey ||
                                    event.ctrlKey ||
                                    (isTouchDevice() &&
                                      list.selection.count() > 0)
                                  ) {
                                    listInteractions.selection.toggle(
                                      entityRow().id
                                    );

                                    return;
                                  }

                                  list.activate.key(entityRow().id, {
                                    reason: 'pointer',
                                    metadata: { event },
                                  });
                                }}
                                onProjectClick={(project, event) => {
                                  const openInNewSplit = event.shiftKey;

                                  openEntity(project, {
                                    openInNewSplit,
                                  });
                                }}
                                onChecked={(selected, shiftKey) =>
                                  listInteractions.selection.set(
                                    entityRow().id,
                                    selected,
                                    { range: shiftKey }
                                  )
                                }
                                entityRowConfig={{
                                  swipeLeftColor: 'bg-success',
                                  swipeLeftRevealedComponent: (
                                    <CheckIcon class="size-8 text-surface" />
                                  ),
                                }}
                              />
                            </SoupEntityContextMenu>
                          )}
                        </Match>
                        <Match
                          when={row.kind === 'section-header' ? row : undefined}
                        >
                          {(section) => (
                            <div id={rowElementId(section().id)} role="row">
                              <div
                                role="gridcell"
                                aria-colspan={columnCount()}
                                class="task-list-pane-cell flex h-8 items-end px-3 pb-1 text-xs font-semibold text-ink-extra-muted"
                              >
                                {section().label}
                              </div>
                            </div>
                          )}
                        </Match>
                        <Match
                          when={
                            row.kind === 'load-more' &&
                            row.groupId !== undefined
                              ? { ...row, groupId: row.groupId }
                              : undefined
                          }
                        >
                          {(continuation) => (
                            <TaskListContinuationRow
                              id={rowElementId(continuation().id)}
                              columnCount={columnCount()}
                              isLoading={continuation().isLoading ?? false}
                              failed={Boolean(
                                source.groupError?.(continuation().groupId)
                              )}
                              onLoad={() =>
                                fireAndForget(
                                  source.loadMoreGroup(continuation().groupId),
                                  'tasks-view'
                                )
                              }
                            />
                          )}
                        </Match>
                      </Switch>
                    )}
                  </ListViewport>
                </Match>
              </Switch>
            </SwipableRowProvider>
            <Show when={selectedTasks().length > 0}>
              <EntitySelectionToolbar
                selected={selectedTasks()}
                onClear={listInteractions.selection.clear}
                list={grid}
                analyticsSource="tasks_view_selection_toolbar"
              />
            </Show>
            <Show when={assigningProjectTasks()}>
              {(assigning) => (
                <ProjectAssignmentDialog
                  taskIds={assigning()}
                  onClose={() => setAssigningProjectTasks(undefined)}
                />
              )}
            </Show>
          </ListLayoutProvider>
        </div>
      </div>
    </MaybeSoupEntityActionDrawerManager>
  );

  return (
    <TaskReferenceLookupContext.Provider value={(id) => tasksById().get(id)}>
      <TaskTreeLinesContext.Provider value={treeLines}>
        {view()}
      </TaskTreeLinesContext.Provider>
    </TaskReferenceLookupContext.Provider>
  );
}
