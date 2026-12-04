import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import CalendarCheckIcon from '@icon/system/regular/calendar-check.svg';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import type { CalendarTask } from '../../core/calendar-task';
import { TaskCheck } from './TaskCheck';

/**
 * One task in the calendar's side panel: its checkbox, its title, a mark
 * while it has time planned, and its bare due day. The row's root carries the
 * task, so it can become a drag source.
 */
export function TaskSidebarRow(props: {
  task: CalendarTask;
  dueLabel?: string;
  urgency?: 'danger' | 'warning';
  planned?: boolean;
  canComplete: boolean;
  /**
   * Its checkbox was pressed and the list still holds it: it reads done until
   * the list lets it go, or until the write is refused.
   */
  completing?: boolean;
  onComplete: () => void;
  onOpen: (event: MouseEvent) => void;
  ref?: (element: HTMLDivElement) => void;
}) {
  const title = () => props.task.title || t('calendar.taskListUntitledTask');
  return (
    <div
      ref={props.ref}
      class="relative isolate min-w-0"
      data-calendar-task={props.task.id}
    >
      <span class="absolute top-1/2 left-(--sidebar-item-inset) z-1 flex size-(--sidebar-icon-slot) -translate-y-1/2 items-center justify-center">
        <TaskCheck
          title={title()}
          statusId={
            props.completing
              ? PROPERTY_OPTION_IDS.STATUS.COMPLETED
              : props.task.statusId
          }
          completed={props.completing || props.task.completed}
          canComplete={props.canComplete && !props.completing}
          onComplete={props.onComplete}
          class="size-(--sidebar-icon-size)"
        />
      </span>
      <ViewSidebar.Item onClick={(event) => props.onOpen(event)}>
        <ViewSidebar.Icon />
        <span class="min-w-0 flex-1 truncate">{title()}</span>
        <Show when={props.planned}>
          <span
            role="img"
            aria-label={t('calendar.taskPlanned')}
            class="flex size-3.5 shrink-0 text-ink-muted"
            data-calendar-task-planned=""
          >
            <CalendarCheckIcon class="size-full" />
          </span>
        </Show>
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
