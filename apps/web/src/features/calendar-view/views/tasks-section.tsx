import {
  CollapsibleSection,
  createCollapsedSidebarSectionsStorage,
  setSidebarSectionCollapsed,
} from '@app/components/view-shell';
import { useCalendarTasksFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import { useUserId } from '@core/context/user';
import { createEffect, on, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { AddSidebarTask } from './add-sidebar-task';
import {
  CalendarSidebarTasksProvider,
  CalendarTasksList,
} from './shared/calendar-tasks-list';

const SECTION_ID = 'tasks';

function CalendarTasksContent() {
  const userId = useUserId();
  const storage = createCollapsedSidebarSectionsStorage({
    key: 'calendar-tasks-sidebar',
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
  let trigger: HTMLButtonElement | undefined;
  const open = () => !sections.collapsedSidebarSectionIds.includes(SECTION_ID);
  const setOpen = (value: boolean) =>
    setSections(
      'collapsedSidebarSectionIds',
      setSidebarSectionCollapsed(SECTION_ID, value)
    );
  return (
    <CalendarSidebarTasksProvider>
      <CollapsibleSection.Root
        sectionId={SECTION_ID}
        sectionLabel={t('calendar.tasks')}
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger
            ref={(element: HTMLButtonElement) => {
              trigger = element;
            }}
          >
            <span class="min-w-0 truncate">{t('calendar.tasks')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <span class="shrink-0 pr-(--sidebar-item-inset) text-xs text-ink-muted">
            {t('calendar.tasksAssignedToMe')}
          </span>
          <AddSidebarTask onAdded={() => setOpen(true)} />
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <CalendarTasksList heading={() => trigger} dragToPlan />
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </CalendarSidebarTasksProvider>
  );
}

/** My open tasks in the calendar's side panel, below the month. */
export function CalendarTasksSection() {
  const enabled = useCalendarTasksFlag();
  return (
    <Show when={enabled()}>
      <CalendarTasksContent />
    </Show>
  );
}
