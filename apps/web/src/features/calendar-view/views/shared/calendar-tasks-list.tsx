import { TaskSidebarList } from '@app/features/calendar/components/tasks/TaskSidebarList';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { useCalendarOpenTasks } from '@app/features/calendar/hooks/use-calendar-tasks';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { TimeTrackingProvider } from '@app/features/time-tracking/time-tracking-provider';
import { lazyNamed } from '@core/util/lazyNamed';
import { createSignal, Show, Suspense } from 'solid-js';
import { PlannedTasks, type PlannedTasksHandle } from './planned-tasks';

const TaskDragSource = lazyNamed(
  () => import('./task-drag-source'),
  'TaskDragSource'
);

/**
 * My open tasks, soonest due first. Both side panels list them; each gives the
 * list its own heading, which takes the keyboard when the last row leaves.
 * With `dragToPlan`, a row dragged onto the grid plans an hour of it there.
 */
export function CalendarTasksList(props: {
  heading: () => HTMLElement | undefined;
  dragToPlan?: boolean;
}) {
  const source = useCalendarOpenTasks();
  const actions = useCalendarTaskActions();
  const sessionsEnabled = useCalendarSessionsFlag();
  const [planning, setPlanning] = createSignal<PlannedTasksHandle>();
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const dragRoot = () =>
    props.dragToPlan && planning()?.canPlan ? root() : undefined;
  const titleOf = (taskId: string) =>
    source.tasks().find((task) => task.id === taskId)?.title ?? '';

  return (
    <>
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
      <TaskSidebarList
        ref={setRoot}
        source={source}
        actions={actions}
        heading={props.heading}
        planned={(taskId) => planning()?.isPlanned(taskId) ?? false}
      />
    </>
  );
}
