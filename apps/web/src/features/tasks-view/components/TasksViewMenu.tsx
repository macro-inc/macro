import { ListViewMenu } from '@app/components/view-shell';
import type { ListControlOption } from '@app/components/view-shell/ListDropdowns';
import { t } from '@app/lib/i18n';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import GanttIcon from '@icon/system/regular/chart-gantt.svg';
import BoardIcon from '@icon/system/regular/kanban.svg';
import ListIcon from '@icon/system/regular/list-bullets.svg';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import type { ButtonSize } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import { taskGroupOptions, taskSortOptions } from '../constants';
import { TASK_BOARD_GROUP_OPTIONS } from '../core/task-board';
import { useTasksView } from '../tasks-view-context';
import type { TasksViewState } from '../types';

/**
 * A layout with its own tab. The tree has none: it is the list with Show
 * subtasks on, and is still stored as the layout `'tree'`.
 */
type TaskLayoutTab = Exclude<TasksViewState['layout'], 'tree'>;

// Built once: the menu keeps a layout tab mounted while its option object is
// the same, and with it the keyboard focus of the tab a person just chose.
const TASK_LAYOUT_OPTIONS: readonly ListControlOption<TaskLayoutTab>[] = [
  {
    id: 'list',
    get label() {
      return t('viewMenus.layoutList');
    },
    icon: () => <ListIcon class="size-4" />,
  },
  {
    id: 'board',
    get label() {
      return t('viewMenus.layoutBoard');
    },
    icon: () => <BoardIcon class="size-4" />,
  },
  {
    id: 'gantt',
    get label() {
      return t('viewMenus.layoutGantt');
    },
    icon: () => <GanttIcon class="size-4" />,
  },
];

export type TasksViewMenuProps = {
  /** A header that opens one menu at a time sets both; without them the menu holds its own state. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Render the trigger as a segment of the surrounding `ButtonGroup`. */
  grouped?: boolean;
  /** On touch, the trigger sits in an in-flow header row. */
  inline?: boolean;
  size?: ButtonSize;
  triggerRef?: (element: HTMLButtonElement) => void;
};

/**
 * The Display button of a task list (`enable-task-columns`): its layout,
 * grouping and sort and, in a list, Show subtasks and its columns. Without
 * the flag it renders nothing, so a host mounts it beside the controls it
 * replaces.
 */
export function TasksViewMenu(props: TasksViewMenuProps) {
  const startDates = useStartDateEnabled();
  const {
    state,
    setState,
    setPrimarySort,
    ganttEnabled,
    treeEnabled,
    columns,
  } = useTasksView();

  const [ownOpen, setOwnOpen] = createSignal(false);
  const open = () => props.open ?? ownOpen();
  const setOpen = (next: boolean) => {
    setOwnOpen(next);
    props.onOpenChange?.(next);
  };
  // True from the first open on.
  const opened = createMemo<boolean>((was) => was || open(), false);

  const layoutTab = (): TaskLayoutTab =>
    state.layout === 'tree' ? 'list' : state.layout;
  const layoutOptions = () =>
    TASK_LAYOUT_OPTIONS.filter(
      (option) => option.id !== 'gantt' || ganttEnabled()
    );
  // Show subtasks draws the list as the tree. A touch device draws the flat
  // list whatever is stored, so it gets no switch.
  const switches = () => {
    if (!treeEnabled() || isTouchDevice() || layoutTab() !== 'list') return [];

    return [
      {
        id: 'subtasks',
        label: t('viewMenus.showSubtasks'),
        checked: state.layout === 'tree',
        onChange: (checked: boolean) =>
          setState('layout', checked ? 'tree' : 'list'),
      },
    ];
  };
  const groupOptions = () =>
    state.layout === 'board'
      ? TASK_BOARD_GROUP_OPTIONS
      : taskGroupOptions(startDates());

  // The Columns section: every column the list offers, the shown ones in the
  // order it draws them. A board and a Gantt chart have no columns, and a
  // phone row has none to choose. `columns.available()` starts the read of the
  // task property definitions, so nothing asks for it before the menu first
  // opens: a list loads without that read.
  const columnItems = createMemo(() => {
    if (!columns.enabled() || isMobile() || !opened()) return undefined;

    const shown = columns.shown().map((column) => column.spec);
    const shownIds = new Set(shown.map((column) => column.id));
    const hidden = columns
      .available()
      .filter((column) => !shownIds.has(column.id));
    return [
      ...shown.map(({ id, label }) => ({ id, label, shown: true })),
      ...hidden.map(({ id, label }) => ({ id, label, shown: false })),
    ];
  });
  const columnsSection = () => {
    const items = columnItems();
    if (!items) return undefined;

    return {
      items,
      modified: columns.modified(),
      onToggle: columns.toggle,
      onReset: columns.reset,
    };
  };

  return (
    <Show when={columns.flag()}>
      <ListViewMenu
        open={open()}
        onOpenChange={setOpen}
        grouped={props.grouped}
        inline={props.inline}
        size={props.size}
        triggerRef={props.triggerRef}
        layout={{
          value: layoutTab(),
          options: layoutOptions(),
          onChange: (layout) => setState('layout', layout),
        }}
        group={{
          value: state.groupBy,
          options: groupOptions(),
          onChange: (groupBy) => setState('groupBy', groupBy),
        }}
        sort={{
          value: state.sort[0]?.id ?? 'updated_at',
          options: taskSortOptions(startDates()),
          onChange: (id) => setPrimarySort(id),
          // As in the filter drawer this sheet replaces: the same sort again
          // reverses it.
          onPickAgain: (id) => setPrimarySort(id),
          // A search keeps the service's order.
          disabledReason: state.search.trim()
            ? t('viewMenus.searchOrder')
            : undefined,
        }}
        switches={switches()}
        columns={columnsSection()}
      />
    </Show>
  );
}
