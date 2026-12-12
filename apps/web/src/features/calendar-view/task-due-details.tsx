import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMemo, Show, untrack } from 'solid-js';
import type { CalendarTaskSelection } from '../calendar/hooks/use-calendar-task-flags';
import type { CalendarTaskItem } from '../calendar/utils/calendar-task-entity';
import { TaskDueDetailsSheet } from './views/mobile/task-due-details';
import {
  TaskDueDetailsPopover,
  type TaskDueDetailsProps,
} from './views/task-due-details';

/** Keep each editor and its queued writes scoped to the task that opened it. */
export function TaskDueDetails(props: TaskDueDetailsProps) {
  return (
    <Show when={props.task.id} keyed>
      {(taskId) => {
        const task = createMemo(
          (last: CalendarTaskItem) =>
            props.task.id === taskId ? props.task : last,
          untrack(() => props.task)
        );
        const selection = createMemo(
          (last: CalendarTaskSelection) =>
            props.selection.task.id === taskId ? props.selection : last,
          untrack(() => props.selection)
        );
        const stable = {
          get task() {
            return task();
          },
          get selection() {
            return selection();
          },
        };
        return (
          <Show
            when={isTouchDevice()}
            fallback={<TaskDueDetailsPopover {...props} {...stable} />}
          >
            <TaskDueDetailsSheet {...props} {...stable} />
          </Show>
        );
      }}
    </Show>
  );
}
