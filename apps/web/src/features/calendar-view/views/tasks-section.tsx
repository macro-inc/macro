import { CollapsibleSection } from '@app/components/view-shell';
import { useCalendarTasksFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { t } from '@app/lib/i18n';
import { Show } from 'solid-js';
import { createSidebarSectionOpen } from '../primitives/create-sidebar-section-open';
import { AddSidebarTask } from './add-sidebar-task';
import {
  CalendarSidebarTasksProvider,
  CalendarTasksList,
} from './shared/calendar-tasks-list';

const SECTION_ID = 'tasks';

function CalendarTasksContent() {
  const section = createSidebarSectionOpen({
    key: 'calendar-tasks-sidebar',
    sectionId: SECTION_ID,
  });
  let trigger: HTMLButtonElement | undefined;
  return (
    <CalendarSidebarTasksProvider>
      <CollapsibleSection.Root
        sectionId={SECTION_ID}
        sectionLabel={t('calendar.tasks')}
        open={section.open()}
        onOpenChange={section.setOpen}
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
          <AddSidebarTask onAdded={() => section.setOpen(true)} />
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
