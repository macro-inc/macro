import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { TaskSidebarList } from '@app/features/calendar/components/tasks/TaskSidebarList';
import { sidebarPlannedLabel } from '@app/features/calendar/core/calendar-session';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { useCalendarOpenTasks } from '@app/features/calendar/hooks/use-calendar-tasks';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { useSidebarTaskSearch } from '@app/features/calendar/hooks/use-sidebar-task-search';
import { createSidebarTaskPreferences } from '@app/features/calendar/primitives/create-sidebar-task-preferences';
import { createSidebarTasks } from '@app/features/calendar/primitives/create-sidebar-tasks';
import { formatCompactCalendarTime } from '@app/features/calendar/utils/time-format';
import { openPlanTime } from '@app/features/time-tracking/plan-time';
import { TimeTrackingProvider } from '@app/features/time-tracking/time-tracking-provider';
import { formatLocale, t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { useUserId } from '@core/context/user';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { lazyNamed } from '@core/util/lazyNamed';
import { createSignal, type ParentProps, Show, Suspense } from 'solid-js';
import { PlannedTasks, type PlannedTasksHandle } from './planned-tasks';
import {
  type SidebarTasks,
  SidebarTasksContext,
  useCalendarSidebarTasks,
} from './sidebar-tasks-context';

const TaskDragSource = lazyNamed(
  () => import('./task-drag-source'),
  'TaskDragSource'
);

/** One membership and query owner for the header picker and its list. */
export function CalendarSidebarTasksProvider(props: ParentProps) {
  const userId = useUserId();
  return (
    <Show when={userId()} keyed>
      {(viewer) => (
        <UserSidebarTasksProvider userId={viewer}>
          {props.children}
        </UserSidebarTasksProvider>
      )}
    </Show>
  );
}

function UserSidebarTasksProvider(props: ParentProps<{ userId: string }>) {
  const preferences = createSidebarTaskPreferences(() => props.userId);
  const sessionsEnabled = useCalendarSessionsFlag();
  const [planning, setPlanning] = createSignal<PlannedTasksHandle>();
  const state = createSidebarTasks(
    preferences,
    () => planning()?.ids() ?? [],
    useCalendarOpenTasks
  );
  const value: SidebarTasks = {
    ...state,
    planning,
    search: useSidebarTaskSearch,
  };
  return (
    <SidebarTasksContext.Provider value={value}>
      <Show when={sessionsEnabled()}>
        <TimeTrackingProvider>
          <PlannedTasks onHandle={setPlanning} />
        </TimeTrackingProvider>
      </Show>
      {props.children}
    </SidebarTasksContext.Provider>
  );
}

/** The same dated and added task rows on desktop and in the phone menu. */
export function CalendarTasksList(props: {
  heading: () => HTMLElement | undefined;
  dragToPlan?: boolean;
}) {
  const sidebar = useCalendarSidebarTasks();
  const source = sidebar.source;
  const planning = sidebar.planning;
  const actions = useCalendarTaskActions();
  const calendarView = useCalendarView();
  const sessionsEnabled = useCalendarSessionsFlag();
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const dragRoot = () =>
    props.dragToPlan && planning()?.canPlan ? root() : undefined;
  const titleOf = (taskId: string) =>
    source.tasks().find((task) => task.id === taskId)?.title ?? '';
  const focusedRow = () => {
    const row = document.activeElement?.closest<HTMLElement>(
      '[data-calendar-task]'
    );
    if (!row || !root()?.contains(row)) return undefined;
    const task = source
      .tasks()
      .find((item) => item.id === row.dataset.calendarTask);
    return task ? { row, task } : undefined;
  };
  const panel = useSplitPanel();
  if (panel)
    registerHotkey({
      hotkey: ['b'],
      hotkeyToken: TOKENS.entity.action.planTime,
      scopeId: panel.splitHotkeyScope,
      description: () => t('timeTracking.planTitle'),
      keyDownHandler: () => {
        const focused = sessionsEnabled() ? focusedRow() : undefined;
        if (!focused) return false;
        const handle = planning();
        if (handle?.nextSession(focused.task.id)) {
          const anchor =
            focused.row.querySelector<HTMLElement>(
              '[data-calendar-task-planned]'
            ) ?? focused.row;
          handle.editSession(focused.task, anchor);
          return true;
        }
        openPlanTime({ id: focused.task.id, name: focused.task.title });
        return true;
      },
      condition: () => sessionsEnabled() && focusedRow() !== undefined,
      registrationType: 'add',
    });

  return (
    <>
      <Show when={dragRoot()} keyed>
        {(element) => (
          <Suspense fallback={null}>
            <TaskDragSource element={element} titleOf={titleOf} />
          </Suspense>
        )}
      </Show>
      <TaskSidebarList
        ref={setRoot}
        source={source}
        actions={actions}
        heading={props.heading}
        timeFormat={calendarView.displaySettings.timeFormat}
        planned={(taskId) => planning()?.isPlanned(taskId) ?? false}
        plannedLabel={(taskId, now) => {
          const session = planning()?.nextSession(taskId);
          if (!session) return undefined;
          return sidebarPlannedLabel(
            new Date(session.startsAt),
            now,
            formatLocale(),
            (date) =>
              formatCompactCalendarTime(
                date,
                calendarView.displaySettings.timeFormat
              )
          );
        }}
        onEditPlanned={(task, anchor) => planning()?.editSession(task, anchor)}
        removable={(id) =>
          sidebar.added().includes(id) &&
          !source.tasks().find((task) => task.id === id)?.due &&
          !planning()?.isPlanned(id)
        }
        onRemove={sidebar.remove}
        emptyLabel={t('calendar.noSidebarTasks')}
      />
    </>
  );
}
