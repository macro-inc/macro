import { SessionDetailsPopover } from './session-details';
import {
  TaskDueDetailsBody,
  type TaskDueDetailsProps,
} from './shared/task-due-details-body';

export type { TaskDueDetailsProps } from './shared/task-due-details-body';

export function TaskDueDetailsPopover(props: TaskDueDetailsProps) {
  return (
    <SessionDetailsPopover
      anchor={() => props.selection.anchor}
      returnFocus={() => props.selection.returnFocus}
      title={props.task.title}
      onClose={props.onClose}
    >
      <TaskDueDetailsBody {...props} />
    </SessionDetailsPopover>
  );
}
