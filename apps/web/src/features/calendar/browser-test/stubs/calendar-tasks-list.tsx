import { SidebarTasksContext } from '@app/features/calendar-view/views/shared/sidebar-tasks-context';
import type { ParentProps } from 'solid-js';

const SOURCE = {
  tasks: () => [],
  loading: () => false,
  error: () => undefined,
  hasMore: () => false,
  loadingMore: () => false,
  loadMore: async () => {},
  refetch: async () => {},
};

// Menu fixtures keep the real Tasks heading and sheet. The dedicated tasks-list
// fixture supplies its own rows and exercises the real membership model.
export function CalendarSidebarTasksProvider(props: ParentProps) {
  return (
    <SidebarTasksContext.Provider
      value={{
        source: SOURCE,
        search: () => SOURCE,
        planning: () => undefined,
        added: () => [],
        add: () => {},
        remove: () => {},
      }}
    >
      {props.children}
    </SidebarTasksContext.Provider>
  );
}

export function CalendarTasksList() {
  return null;
}
