import { ListViewMenu, SelectionRow } from '@app/components/view-shell';
import type { ListControlOption } from '@app/components/view-shell/ListDropdowns';
import { t } from '@app/lib/i18n';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import CalendarPlusIcon from '@icon/system/regular/calendar-plus.svg';
import GanttIcon from '@icon/system/regular/chart-gantt.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import ProjectIcon from '@icon/system/regular/cube.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import BoardIcon from '@icon/system/regular/kanban.svg';
import ListIcon from '@icon/system/regular/list-bullets.svg';
import ProhibitIcon from '@icon/system/regular/prohibit.svg';
import StatusIcon from '@icon/system/regular/task-in-progress.svg';
import TitleIcon from '@icon/system/regular/text-aa.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import PriorityIcon from '@icon/wide-priority-none.svg';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import type { ButtonSize } from '@ui';
import {
  type Component,
  createMemo,
  createSignal,
  type JSX,
  Show,
} from 'solid-js';
import { taskGroupOptions, taskSortOptions } from '../constants';
import { TASK_BOARD_GROUP_OPTIONS } from '../core/task-board';
import { isCustomTaskColumn } from '../core/task-columns';
import {
  setTaskTreeDepth,
  TASK_TREE_DEPTH_ALL,
  TASK_TREE_DEPTH_MAX,
  TASK_TREE_DEPTH_MIN,
  taskTreeDepth,
} from '../core/task-tree-expansion';
import { useTasksView } from '../tasks-view-context';
import type { TasksViewState } from '../types';
import { taskColumnIcon } from './task-list/task-column-icons';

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

type OptionIcon = Component<JSX.SvgSVGAttributes<SVGSVGElement>>;

/**
 * Neutral icons for the Grouping and Sort options, by option id: the muted
 * ink color, never a status or priority color.
 */
const OPTION_ICONS: Record<string, OptionIcon> = {
  none: ProhibitIcon,
  status: StatusIcon,
  priority: PriorityIcon,
  assignee: UsersIcon,
  project: ProjectIcon,
  date: CalendarIcon,
  due_date: CalendarIcon,
  due_date_earliest: CalendarIcon,
  due_date_latest: CalendarIcon,
  start_date: CalendarPlusIcon,
  start_date_earliest: CalendarPlusIcon,
  start_date_latest: CalendarPlusIcon,
  updated_at: ClockIcon,
  created_at: CalendarPlusIcon,
  viewed_at: EyeIcon,
  title: TitleIcon,
};

// One draw function per icon, built once: the menu compares options by
// content, so the same function keeps an option the same.
const OPTION_ICON_DRAWS = new Map(
  Object.values(OPTION_ICONS).map((Icon) => [
    Icon,
    () => <Icon class="size-4 shrink-0 text-ink-muted" />,
  ])
);

function withIcons<TId extends string>(
  options: readonly ListControlOption<TId>[]
): ListControlOption<TId>[] {
  return options.map((option) => {
    const Icon = OPTION_ICONS[option.id];
    return Icon ? { ...option, icon: OPTION_ICON_DRAWS.get(Icon) } : option;
  });
}

// One option per level, then All. Built once, with labels read when drawn.
const TREE_DEPTH_OPTIONS: readonly ListControlOption<string>[] = [
  ...Array.from(
    { length: TASK_TREE_DEPTH_MAX - TASK_TREE_DEPTH_MIN + 1 },
    (_, index) => TASK_TREE_DEPTH_MIN + index
  ).map((depth) => ({
    id: String(depth),
    get label() {
      return t('viewMenus.subtaskDepthLevels', { count: depth });
    },
  })),
  {
    id: String(TASK_TREE_DEPTH_ALL),
    get label() {
      return t('viewMenus.subtaskDepthAll');
    },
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

  // The Columns section: every column the list offers, built-in then custom
  // by name, so a toggle never moves a pill. A board and a Gantt chart have no
  // columns, and a phone row has none to choose. `columns.available()` starts
  // the read of the task property definitions, so nothing asks for it before
  // the menu first opens: a list loads without that read.
  const columnItems = createMemo(() => {
    if (!columns.enabled() || isMobile() || !opened()) return undefined;

    const available = columns.available();
    const shownIds = new Set(columns.shown().map((column) => column.spec.id));
    return available.map((column) => ({
      id: column.id,
      label: column.label,
      icon: taskColumnIcon(column),
      shown: shownIds.has(column.id),
      // Only a definition a person made: system properties are built in.
      custom: isCustomTaskColumn(column),
    }));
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
          options: withIcons(groupOptions()),
          onChange: (groupBy) => setState('groupBy', groupBy),
        }}
        sort={{
          value: state.sort[0]?.id ?? 'updated_at',
          options: withIcons(taskSortOptions(startDates())),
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
        listProperties={
          // The touch sheet draws no List options rows.
          state.layout === 'tree' ? (
            <SelectionRow
              label={t('viewMenus.subtaskDepth')}
              selection={{
                value: String(taskTreeDepth(state)),
                options: TREE_DEPTH_OPTIONS,
                onChange: (depth) => setTaskTreeDepth(setState, Number(depth)),
              }}
            />
          ) : undefined
        }
        columns={columnsSection()}
      />
    </Show>
  );
}
