import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { TaskSidebarRow } from '@app/features/calendar/components/tasks/TaskSidebarRow';
import { taskDueLabel } from '@app/features/calendar/core/calendar-task';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { useCalendarOpenTasks } from '@app/features/calendar/hooks/use-calendar-tasks';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { calendarTaskUrgency } from '@app/features/calendar/utils/calendar-task-entity';
import { createDateBucketBoundariesSignal } from '@app/features/tasks-view/primitives/create-date-bucket-boundaries';
import { openPlanTime } from '@app/features/time-tracking/plan-time';
import { TimeTrackingProvider } from '@app/features/time-tracking/time-tracking-provider';
import { formatLocale, t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui';
import { cn } from '@ui/utils/classname';
import { createSignal, Match, Show, Suspense, Switch } from 'solid-js';
import { PlannedTasks, type PlannedTasksHandle } from './planned-tasks';

const TaskDragSource = lazyNamed(
  () => import('./task-drag-source'),
  'TaskDragSource'
);

const INLINE_LIMIT = 5;

/**
 * My open tasks, soonest due first: the first five, and the rest on request.
 * Both side panels list them; each gives the list its own heading. With
 * `dragToPlan`, a row dragged onto the grid plans an hour of it there.
 */
export function CalendarTasksList(props: { dragToPlan?: boolean }) {
  const source = useCalendarOpenTasks();
  const sessionsEnabled = useCalendarSessionsFlag();
  const [planning, setPlanning] = createSignal<PlannedTasksHandle>();
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const dragRoot = () =>
    props.dragToPlan && planning()?.canPlan ? root() : undefined;
  const titleOf = (taskId: string) =>
    source.tasks().find((task) => task.id === taskId)?.title ?? '';
  const actions = useCalendarTaskActions();
  const calendar = createDateBucketBoundariesSignal();
  // The choice outlives count changes, as the team out-of-office list's does.
  const [expanded, setExpanded] = createSignal(false);
  const hiddenCount = () => source.tasks().length - INLINE_LIMIT;
  const shown = () =>
    expanded() ? source.tasks() : source.tasks().slice(0, INLINE_LIMIT);
  const today = () => {
    calendar();
    return new Date();
  };
  const dueLabel = (due: Date | undefined) =>
    due ? taskDueLabel(due, today(), formatLocale()) : undefined;
  const toggleLabel = () => {
    if (expanded()) return t('common.showLess');
    if (source.hasMore()) return t('calendar.moreTasks');
    return t('calendar.moreEvents', { count: hiddenCount() });
  };
  const toggle = (button: HTMLElement) => {
    setExpanded((value) => !value);
    button.scrollIntoView({ block: 'nearest' });
  };
  const focusedTask = () => {
    const row = document.activeElement?.closest<HTMLElement>(
      '[data-calendar-task]'
    );
    if (!row || !root()?.contains(row)) return undefined;
    return source.tasks().find((task) => task.id === row.dataset.calendarTask);
  };
  const panel = useSplitPanel();
  if (panel)
    registerHotkey({
      hotkey: ['b'],
      hotkeyToken: TOKENS.entity.action.planTime,
      scopeId: panel.splitHotkeyScope,
      description: () => t('timeTracking.planTitle'),
      keyDownHandler: () => {
        const task = sessionsEnabled() ? focusedTask() : undefined;
        if (!task) return false;
        openPlanTime({ id: task.id, name: task.title });
        return true;
      },
      condition: () => sessionsEnabled() && focusedTask() !== undefined,
      registrationType: 'add',
    });

  return (
    <div ref={setRoot} class="flex min-w-0 flex-col gap-(--sidebar-row-gap)">
      <Show when={sessionsEnabled()}>
        <TimeTrackingProvider>
          <PlannedTasks onHandle={setPlanning} />
        </TimeTrackingProvider>
      </Show>
      <Show when={dragRoot()} keyed>
        {(element) => (
          <Suspense>
            <TaskDragSource element={element} titleOf={titleOf} />
          </Suspense>
        )}
      </Show>
      <Switch>
        <Match when={source.loading()}>
          <ListSkeleton.Root label={t('calendar.loadingTasks')}>
            <ListSkeleton.Row>
              <ListSkeleton.Bar class="h-4 w-36" />
            </ListSkeleton.Row>
            <ListSkeleton.Row>
              <ListSkeleton.Bar class="h-4 w-28" />
            </ListSkeleton.Row>
          </ListSkeleton.Root>
        </Match>
        <Match when={source.error() && source.tasks().length === 0}>
          <Button
            variant="ghost"
            size="xs"
            class="self-start"
            onClick={() => fireAndForget(source.refetch(), 'calendar.tasks')}
          >
            {t('calendar.retryTasks')}
          </Button>
        </Match>
        <Match when={source.tasks().length === 0}>
          <span class="px-(--sidebar-item-inset) py-1 text-xs text-ink-muted">
            {t('calendar.noOpenTasks')}
          </span>
        </Match>
        <Match when={source.tasks().length > 0}>
          <div
            class={cn(
              'flex min-w-0 flex-col gap-(--sidebar-row-gap)',
              expanded() && hiddenCount() > 0 && 'max-h-120 overflow-y-auto'
            )}
          >
            <Key each={shown()} by={(task) => task.id}>
              {(task) => (
                <TaskSidebarRow
                  task={task()}
                  dueLabel={dueLabel(task().due)}
                  urgency={calendarTaskUrgency(task(), calendar(), Date.now())}
                  planned={planning()?.isPlanned(task().id) ?? false}
                  canComplete={actions.canComplete(task())}
                  onComplete={() => actions.complete(task(), 'sidebar')}
                  onOpen={() => actions.open(task(), 'sidebar')}
                />
              )}
            </Key>
          </div>
          <Show when={hiddenCount() > 0 || source.hasMore()}>
            <div class="flex items-center gap-1">
              <Show when={hiddenCount() > 0}>
                <Button
                  variant="ghost"
                  size="xs"
                  class="scroll-mb-(--sidebar-content-inset)"
                  aria-expanded={expanded()}
                  onClick={(event) => toggle(event.currentTarget)}
                >
                  {toggleLabel()}
                </Button>
              </Show>
              <Show
                when={(expanded() || hiddenCount() <= 0) && source.hasMore()}
              >
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={source.loadingMore()}
                  onClick={() => {
                    setExpanded(true);
                    fireAndForget(source.loadMore(), 'calendar.tasks');
                  }}
                >
                  {t('common.showMore')}
                </Button>
              </Show>
            </div>
          </Show>
        </Match>
      </Switch>
    </div>
  );
}
