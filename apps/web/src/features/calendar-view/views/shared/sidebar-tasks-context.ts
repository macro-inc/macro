import type { createSidebarTaskPreferences } from '@app/features/calendar/primitives/create-sidebar-task-preferences';
import type { SidebarTaskSource as TaskSidebarListSource } from '@app/features/calendar/primitives/create-sidebar-tasks';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { PlannedTasksHandle } from './planned-tasks';

/** Shared added-task and planned-task membership owned once per calendar workspace. */
export type CalendarTaskMembership = {
  preferences: ReturnType<typeof createSidebarTaskPreferences>;
  planning: Accessor<PlannedTasksHandle | undefined>;
  extraTaskIds: Accessor<readonly string[]>;
};

export const CalendarTaskMembershipContext =
  createContext<CalendarTaskMembership>();

export function useCalendarTaskMembership() {
  return useContext(CalendarTaskMembershipContext);
}

export type SidebarTasks = {
  source: TaskSidebarListSource;
  search: (text: Accessor<string>) => TaskSidebarListSource;
  planning: () => PlannedTasksHandle | undefined;
  added: () => readonly string[];
  add: (task: CalendarTaskItem) => void;
  remove: (id: string) => void;
};

export const SidebarTasksContext = createContext<SidebarTasks>();

export function useCalendarSidebarTasks() {
  const state = useContext(SidebarTasksContext);
  if (!state) throw new Error('Calendar tasks require their provider');
  return state;
}
