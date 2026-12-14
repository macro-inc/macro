import { createContext, useContext } from 'solid-js';
import type { TaskEntityWithProperties } from '../types/entity';

/**
 * Finds a referenced task the surrounding list has already loaded, so a
 * reference pill can draw the task's status icon without a read of its own.
 * A list that has the tasks provides it; elsewhere there is none, and the
 * pill takes the status from its preview. Undefined for a task the list
 * lacks.
 */
export type TaskReferenceLookup = (
  taskId: string
) => TaskEntityWithProperties | undefined;

export const TaskReferenceLookupContext = createContext<TaskReferenceLookup>();

export const useTaskReferenceLookup = () =>
  useContext(TaskReferenceLookupContext);
