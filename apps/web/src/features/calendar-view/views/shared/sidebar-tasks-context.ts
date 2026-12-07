import type { SidebarTaskSource as TaskSidebarListSource } from '@app/features/calendar/primitives/create-sidebar-tasks';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { PlannedTasksHandle } from './planned-tasks';

export type SidebarTasks = {
  source: TaskSidebarListSource;
  search: (text: Accessor<string>) => TaskSidebarListSource;
  planning: () => PlannedTasksHandle | undefined;
  added: () => readonly string[];
  add: (task: CalendarTaskItem) => void;
  remove: (id: string) => void;
  reveal: () => string | undefined;
};

export const SidebarTasksContext = createContext<SidebarTasks>();

export function useCalendarSidebarTasks() {
  const state = useContext(SidebarTasksContext);
  if (!state) throw new Error('Calendar tasks require their provider');
  return state;
}
