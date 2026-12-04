import {
  createCollapsedSidebarSectionsStorage,
  setSidebarSectionCollapsed,
} from '@app/components/view-shell';
import { makePersistedState } from '@app/lib/persistence';
import { useUserId } from '@core/context/user';
import { createEffect, on } from 'solid-js';
import { createStore } from 'solid-js/store';

/** Whether a calendar sidebar section is open, remembered per account across reloads. */
export function createSidebarSectionOpen(options: {
  key: string;
  sectionId: string;
}) {
  const userId = useUserId();
  const storage = createCollapsedSidebarSectionsStorage({
    key: options.key,
    userId,
    restore: true,
  });
  const [sections, setSections] = makePersistedState(
    createStore({ collapsedSidebarSectionIds: [] as string[] }),
    { storages: storage }
  );
  createEffect(
    on(
      userId,
      () => {
        const restored = storage.restore(sections);
        setSections(
          'collapsedSidebarSectionIds',
          restored?.collapsedSidebarSectionIds ?? []
        );
      },
      { defer: true }
    )
  );
  return {
    open: () =>
      !sections.collapsedSidebarSectionIds.includes(options.sectionId),
    setOpen: (open: boolean) =>
      setSections(
        'collapsedSidebarSectionIds',
        setSidebarSectionCollapsed(options.sectionId, open)
      ),
  };
}
