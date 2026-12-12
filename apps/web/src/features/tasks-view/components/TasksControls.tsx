import {
  ListFilterDropdown,
  ListGroupDropdown,
  ListSortDropdown,
  useViewControlHotkeys,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import GanttIcon from '@icon/system/regular/chart-gantt.svg';
import BoardIcon from '@icon/system/regular/kanban.svg';
import ListIcon from '@icon/system/regular/list-bullets.svg';
import TreeIcon from '@icon/system/regular/tree-structure.svg';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { ButtonGroup, cn } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import { createSignal, Show } from 'solid-js';
import { taskGroupOptions, taskSortOptions } from '../constants';
import { TASK_BOARD_GROUP_OPTIONS } from '../core/task-board';
import { useTaskFilters } from '../filters/use-task-filters';
import { useTasksView } from '../tasks-view-context';
import { TASKS_TOUR } from '../tour';
import { TasksFilterDrawer } from './TasksFilterDrawer';
import { TasksViewMenu } from './TasksViewMenu';
import { TaskDueDateRangeDialog } from './task-due-date-range-dialog';

export type TasksControlsProps = {
  /** On touch, the filter trigger sits in an in-flow header row. */
  inline?: boolean;
  /** Hides the layout switch (List, Board, Tree, Gantt) when the header has no room. */
  hideLayout?: boolean;
  /** Hides the view options (sort and group, or the Display menu) when the header has no room. */
  hideViewOptions?: boolean;
};

export function TasksControls(props: TasksControlsProps) {
  return (
    <Show
      when={!isTouchDevice()}
      fallback={
        <>
          <TasksFilterDrawer inline={props.inline} />
          <TasksViewMenu inline={props.inline} />
        </>
      }
    >
      <DesktopTasksControls
        hideLayout={props.hideLayout}
        hideViewOptions={props.hideViewOptions}
      />
    </Show>
  );
}

function DesktopTasksControls(
  props: Pick<TasksControlsProps, 'hideLayout' | 'hideViewOptions'>
) {
  const startDates = useStartDateEnabled();
  const panel = useSplitPanelOrThrow();
  const {
    state,
    setPrimarySort,
    setState,
    ganttEnabled,
    treeEnabled,
    columns,
  } = useTasksView();
  const filters = useTaskFilters();
  // `sort` is the menu that holds the sort: the Sort dropdown, or the Display
  // menu that replaces it with `enable-task-columns`.
  const [openMenu, setOpenMenu] = createSignal<'filters' | 'sort'>();
  let filterTrigger: HTMLButtonElement | undefined;
  let sortTrigger: HTMLButtonElement | undefined;

  const handleMenuOpenChange =
    (menu: 'filters' | 'sort') => (open: boolean) => {
      setOpenMenu((current) => {
        if (open) return menu;
        return current === menu ? undefined : current;
      });
    };
  const isSearching = () => !!state.search.trim();

  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    filter: {
      description: () => t('tasksView.filterTasks'),
      run: () => {
        if (!filterTrigger) return false;

        setOpenMenu('filters');
        return true;
      },
    },
    sort: {
      description: () => t('tasksView.sortTasks'),
      // A sort menu hidden with the header's view options has no trigger to
      // open beside. The Display menu stays during a search; the dropdown goes.
      condition: () =>
        !props.hideViewOptions && (columns.flag() || !isSearching()),
      run: () => {
        if (!sortTrigger) return false;

        setOpenMenu('sort');
        return true;
      },
    },
  });

  const primarySort = () => state.sort[0]?.id ?? 'updated_at';

  const groupOptions = () => {
    if (state.layout !== 'board') {
      return taskGroupOptions(startDates());
    }

    return TASK_BOARD_GROUP_OPTIONS;
  };

  return (
    <>
      <HeaderActionGroup label={t('tasksView.taskFilters')} size="md">
        <div class="shrink-0" ref={tourTarget(TASKS_TOUR.filter)}>
          <ListFilterDropdown
            grouped
            size={filters.activeCount() ? 'md' : 'icon-md'}
            label={t('tasksView.filterTasks')}
            activeCount={filters.activeCount()}
            groups={filters.groups()}
            open={openMenu() === 'filters'}
            onOpenChange={handleMenuOpenChange('filters')}
            triggerRef={(element) => (filterTrigger = element)}
            isSelected={filters.isSelected}
            selectedIds={filters.selectedIds}
            onSelectionChange={filters.setSelected}
            onClear={filters.clear}
            aiFilter={{
              placeholder: t('tasksView.filterWithAi'),
              onSubmit: filters.applyDescription,
            }}
          />
        </div>
      </HeaderActionGroup>
      {/* Wrappers the header's row keeps, so hiding a group never adds or removes a child. */}
      <Show
        when={!columns.flag()}
        fallback={
          <div class={cn('contents', props.hideViewOptions && 'hidden')}>
            <HeaderActionGroup label={t('viewMenus.taskDisplay')} size="md">
              <TasksViewMenu
                grouped
                size="icon-md"
                open={openMenu() === 'sort'}
                onOpenChange={handleMenuOpenChange('sort')}
                triggerRef={(element) => (sortTrigger = element)}
              />
            </HeaderActionGroup>
          </div>
        }
      >
        <div class={cn('contents', props.hideLayout && 'hidden')}>
          <HeaderActionGroup label={t('tasksView.taskLayout')} size="md">
            <ButtonGroup.Button
              aria-label={t('viewMenus.layoutList')}
              tooltip={t('viewMenus.layoutList')}
              variant="ghost"
              size="icon-md"
              aria-pressed={state.layout === 'list'}
              onClick={() => setState('layout', 'list')}
            >
              <ListIcon class="size-4" />
            </ButtonGroup.Button>
            <ButtonGroup.Button
              aria-label={t('viewMenus.layoutBoard')}
              tooltip={t('viewMenus.layoutBoard')}
              variant="ghost"
              size="icon-md"
              aria-pressed={state.layout === 'board'}
              onClick={() => setState('layout', 'board')}
            >
              <BoardIcon class="size-4" />
            </ButtonGroup.Button>
            <Show when={treeEnabled()}>
              <ButtonGroup.Button
                aria-label={t('tasksView.layoutTree')}
                tooltip={t('tasksView.layoutTree')}
                variant="ghost"
                size="icon-md"
                aria-pressed={state.layout === 'tree'}
                onClick={() => setState('layout', 'tree')}
              >
                <TreeIcon class="size-4" />
              </ButtonGroup.Button>
            </Show>
            <Show when={ganttEnabled()}>
              <ButtonGroup.Button
                aria-label={t('viewMenus.layoutGantt')}
                tooltip={t('viewMenus.layoutGantt')}
                variant="ghost"
                size="icon-md"
                aria-pressed={state.layout === 'gantt'}
                onClick={() => setState('layout', 'gantt')}
              >
                <GanttIcon class="size-4" />
              </ButtonGroup.Button>
            </Show>
          </HeaderActionGroup>
        </div>
        <div class={cn('contents', props.hideViewOptions && 'hidden')}>
          <HeaderActionGroup label={t('tasksView.taskViewOptions')} size="md">
            <Show when={!isSearching()}>
              <ListSortDropdown
                grouped
                size="icon-md"
                label={t('tasksView.sortTasks')}
                value={primarySort()}
                options={taskSortOptions(startDates())}
                open={openMenu() === 'sort'}
                onChange={setPrimarySort}
                onOpenChange={handleMenuOpenChange('sort')}
                triggerRef={(element) => (sortTrigger = element)}
              />
            </Show>
            <ListGroupDropdown
              grouped
              size="icon-md"
              label={t('viewMenus.groupBy')}
              value={state.groupBy}
              options={groupOptions()}
              onChange={(groupBy) => setState('groupBy', groupBy)}
            />
          </HeaderActionGroup>
        </div>
      </Show>
      <TaskDueDateRangeDialog
        value={filters.customRange()}
        onChange={filters.setCustomRange}
        onApply={filters.applyCustomRange}
      />
    </>
  );
}
