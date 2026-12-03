import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import type { CalendarTask } from '../../core/calendar-task';
import { TaskCheck } from './TaskCheck';

/**
 * One task in the calendar's side panel: its checkbox, its title and its bare
 * due day. The row's root carries the task, so it can become a drag source.
 */
export function TaskSidebarRow(props: {
  task: CalendarTask;
  dueLabel?: string;
  urgency?: 'danger' | 'warning';
  canComplete: boolean;
  onComplete: () => void;
  onOpen: (event: MouseEvent) => void;
  ref?: (element: HTMLDivElement) => void;
}) {
  const title = () => props.task.title || t('calendar.untitledTask');
  return (
    <div
      ref={props.ref}
      class="relative isolate min-w-0"
      data-calendar-task={props.task.id}
    >
      <span class="absolute top-1/2 left-(--sidebar-item-inset) z-1 flex size-(--sidebar-icon-slot) -translate-y-1/2 items-center justify-center">
        <TaskCheck
          title={title()}
          statusId={props.task.statusId}
          completed={props.task.completed}
          canComplete={props.canComplete}
          onComplete={props.onComplete}
          class="size-(--sidebar-icon-size)"
        />
      </span>
      <ViewSidebar.Item onClick={(event) => props.onOpen(event)}>
        <ViewSidebar.Icon />
        <span class="min-w-0 flex-1 truncate">{title()}</span>
        <Show when={props.dueLabel}>
          {(label) => (
            <span
              class={cn('shrink-0 text-xs', {
                'text-failure': props.urgency === 'danger',
                'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]':
                  props.urgency === 'warning',
              })}
            >
              {label()}
            </span>
          )}
        </Show>
      </ViewSidebar.Item>
    </div>
  );
}
