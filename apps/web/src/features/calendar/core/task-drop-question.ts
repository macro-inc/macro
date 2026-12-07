import type { MachineDef, Transition } from '@macro-inc/machine';
import type { CalendarTask } from './calendar-task';
import type { CalendarTaskDrop, TaskDropChoice } from './task-drop';

export type WaitingTaskDrop<Task extends CalendarTask> = {
  task: Task;
  start: Date;
  choice: TaskDropChoice;
  error?: string;
};

export type TaskDropState<Task extends CalendarTask> =
  | { t: 'closed' }
  | { t: 'loading'; drop: CalendarTaskDrop }
  | { t: 'choosing'; drop: WaitingTaskDrop<Task> }
  | { t: 'planning'; drop: WaitingTaskDrop<Task> };

export type TaskDropEvent<Task extends CalendarTask> =
  | { t: 'drop'; drop: CalendarTaskDrop }
  | { t: 'close' }
  | { t: 'loaded'; task: Task | undefined; planRefused: boolean }
  | { t: 'choose'; choice: TaskDropChoice }
  | { t: 'confirm' }
  | { t: 'planned'; failure: string | undefined };

export type TaskDropCommand<Task extends CalendarTask> = {
  t: 'set-due';
  task: Task;
  at: Date;
  allDay: boolean;
};

/** Closing or dropping again leaves the old read or plan's scope. */
export function taskDropQuestionDef<Task extends CalendarTask>(): MachineDef<
  TaskDropState<Task>,
  TaskDropEvent<Task>,
  TaskDropCommand<Task>
> {
  const replace = (
    event: TaskDropEvent<Task>
  ): Transition<TaskDropState<Task>, TaskDropCommand<Task>> | undefined => {
    if (event.t === 'close') return { state: { t: 'closed' } };
    if (event.t === 'drop')
      return { state: { t: 'loading', drop: event.drop } };
  };

  return {
    closed: { on: (_state, event) => replace(event) },
    loading: {
      on: (state, event) => {
        if (event.t !== 'loaded') return replace(event);
        if (!event.task) return { state: { t: 'closed' } };
        if (state.drop.allDay)
          return {
            state: { t: 'closed' },
            commands: [
              {
                t: 'set-due',
                task: event.task,
                at: state.drop.date,
                allDay: true,
              },
            ],
          };
        return {
          state: {
            t: 'choosing',
            drop: {
              task: event.task,
              start: state.drop.date,
              choice: event.planRefused ? 'due' : 'plan',
            },
          },
        };
      },
    },
    choosing: {
      on: (state, event) => {
        if (event.t === 'choose')
          return {
            state: {
              t: 'choosing',
              drop: { ...state.drop, choice: event.choice, error: undefined },
            },
          };
        if (event.t !== 'confirm') return replace(event);
        if (state.drop.choice === 'plan')
          return {
            state: { t: 'planning', drop: { ...state.drop, error: undefined } },
          };
        return {
          state: { t: 'closed' },
          commands: [
            {
              t: 'set-due',
              task: state.drop.task,
              at: state.drop.start,
              allDay: false,
            },
          ],
        };
      },
    },
    planning: {
      on: (state, event) => {
        if (event.t !== 'planned') return replace(event);
        return {
          state: event.failure
            ? { t: 'choosing', drop: { ...state.drop, error: event.failure } }
            : { t: 'closed' },
        };
      },
    },
  };
}
