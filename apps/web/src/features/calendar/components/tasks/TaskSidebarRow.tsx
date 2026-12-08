import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import CalendarCheckIcon from '@icon/system/regular/calendar-check.svg';
import FlagIcon from '@icon/system/regular/flag.svg';
import XIcon from '@icon/system/regular/x.svg';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { Button } from '@ui';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import type { CalendarTask } from '../../core/calendar-task';
import { TaskCheck } from './TaskCheck';

/**
 * One task in the calendar's side panel: its checkbox, its title, a separate
 * clickable planned-time mark, and its due date with a flag. The row's root
 * carries the task, so it can become a drag source.
 */
export function TaskSidebarRow(props: {
  task: CalendarTask;
  dueLabel?: string;
  urgency?: 'danger' | 'warning';
  planned?: boolean;
  plannedLabel?: string;
  canComplete: boolean;
  /**
   * Its checkbox was pressed and the list still holds it: it reads done until
   * the list lets it go, or until the write is refused.
   */
  completing?: boolean;
  onComplete: () => void;
  onOpen: (event: MouseEvent) => void;
  onEditPlanned?: (anchor: HTMLElement) => void;
  onRemove?: () => void;
  ref?: (element: HTMLDivElement) => void;
}) {
  const title = () => props.task.title || t('calendar.taskListUntitledTask');
  const stopDrag = (event: Event) => event.stopPropagation();

  return (
    <div
      ref={props.ref}
      class={cn(
        'group/task relative isolate flex min-w-0 items-center rounded-lg not-touch:hover:bg-hover',
        props.onRemove && 'pr-7 touch:pr-10'
      )}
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
      <ViewSidebar.Item
        class="w-auto min-w-0 flex-1 shrink not-disabled:hover:bg-transparent group-hover/task:text-ink"
        onClick={(event) => props.onOpen(event)}
      >
        <ViewSidebar.Icon />
        <span class="min-w-0 flex-1 truncate">{title()}</span>
      </ViewSidebar.Item>
      <Show when={props.planned || props.dueLabel}>
        <div class="flex shrink-0 items-center gap-1.5 pr-(--sidebar-item-inset)">
          <Show when={props.planned}>
            <Show
              when={props.onEditPlanned}
              fallback={
                <span
                  role="img"
                  aria-label={t('calendar.taskPlanned')}
                  class="inline-flex h-5 shrink-0 items-center gap-1 rounded-md border border-accent/30 bg-accent-bg px-1.5 text-xs font-medium text-accent-ink tabular-nums"
                  data-calendar-task-planned=""
                >
                  <CalendarCheckIcon
                    aria-hidden="true"
                    class="size-3 shrink-0"
                  />
                  <Show when={props.plannedLabel}>
                    {(label) => <span>{label()}</span>}
                  </Show>
                </span>
              }
            >
              {(edit) => (
                <button
                  type="button"
                  data-calendar-task-planned=""
                  aria-label={
                    props.plannedLabel
                      ? t('calendar.editPlannedTime', {
                          time: props.plannedLabel,
                        })
                      : t('calendar.taskPlanned')
                  }
                  class="inline-flex h-5 shrink-0 items-center gap-1 rounded-md border border-accent/30 bg-accent-bg px-1.5 text-xs font-medium text-accent-ink tabular-nums outline-none focus-visible:outline-2 focus-visible:outline-accent not-touch:hover:bg-accent-hover touch:min-h-11 touch:px-2.5"
                  on:pointerdown={stopDrag}
                  on:mousedown={stopDrag}
                  onClick={(event) => {
                    event.stopPropagation();
                    edit()(event.currentTarget);
                  }}
                >
                  <CalendarCheckIcon
                    aria-hidden="true"
                    class="size-3 shrink-0"
                  />
                  <Show when={props.plannedLabel}>
                    {(label) => <span>{label()}</span>}
                  </Show>
                </button>
              )}
            </Show>
          </Show>
          <Show when={props.dueLabel}>
            {(label) => (
              <span
                data-calendar-task-due-label=""
                class={cn(
                  'inline-flex shrink-0 items-center gap-0.5 text-xs tabular-nums',
                  {
                    'text-ink-muted': !props.urgency,
                    'text-failure': props.urgency === 'danger',
                    'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]':
                      props.urgency === 'warning',
                  }
                )}
              >
                <FlagIcon aria-hidden="true" class="size-2.5 shrink-0" />
                <span>{label()}</span>
              </span>
            )}
          </Show>
        </div>
      </Show>
      <Show when={props.onRemove}>
        <Button
          variant="ghost"
          size="icon-xs"
          class="absolute right-0 top-1/2 -translate-y-1/2 not-touch:opacity-0 group-hover/task:opacity-100 group-focus-within/task:opacity-100"
          aria-label={t('calendar.removeSidebarTask', { title: title() })}
          on:pointerdown={stopDrag}
          on:mousedown={stopDrag}
          onClick={() => props.onRemove?.()}
        >
          <XIcon class="size-3" />
        </Button>
      </Show>
    </div>
  );
}
