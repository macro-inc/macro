import { SidebarTaskPicker } from '@app/features/calendar/components/tasks/SidebarTaskPicker';
import { createMemo, createSignal } from 'solid-js';
import { useCalendarSidebarTasks } from './sidebar-tasks-context';

/** Mounted only while the picker is open. Search stays scoped to my open, undated tasks. */
export function CalendarSidebarTaskPicker(props: {
  onClose: () => void;
  onAdded?: () => void;
}) {
  const sidebar = useCalendarSidebarTasks();
  const [query, setQuery] = createSignal('');
  const source = sidebar.search(query);
  const tasks = createMemo(() =>
    source
      .tasks()
      .filter(
        (task) =>
          !sidebar.added().includes(task.id) &&
          !sidebar.planning()?.isPlanned(task.id)
      )
  );
  return (
    <SidebarTaskPicker
      source={{
        ...source,
        tasks,
        loading: source.loading,
      }}
      query={query()}
      onQueryChange={setQuery}
      onClose={props.onClose}
      onPick={(task) => {
        sidebar.add(task);
        props.onAdded?.();
        props.onClose();
      }}
    />
  );
}
