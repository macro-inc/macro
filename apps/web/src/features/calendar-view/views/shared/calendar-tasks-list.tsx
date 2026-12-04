import { TaskSidebarList } from '@app/features/calendar/components/tasks/TaskSidebarList';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { useCalendarOpenTasks } from '@app/features/calendar/hooks/use-calendar-tasks';

/**
 * My open tasks, soonest due first. Both side panels list them; each gives the
 * list its own heading, which takes the keyboard when the last row leaves.
 */
export function CalendarTasksList(props: {
  heading: () => HTMLElement | undefined;
}) {
  const source = useCalendarOpenTasks();
  const actions = useCalendarTaskActions();
  return (
    <TaskSidebarList
      source={source}
      actions={actions}
      heading={props.heading}
    />
  );
}
