import {
  type CalendarTaskDayItem,
  isTaskDayItem,
} from '@app/features/calendar/core/calendar-task';
import type { CalendarTaskRowActions } from '@app/features/calendar/hooks/use-calendar-task-flags';
import type {
  CalendarEvent,
  CalendarTimeFormat,
} from '@app/features/calendar/types';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { formatLocale, t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button } from '@ui';
import { For, Show } from 'solid-js';
import { PhoneMonthEvent } from '../PhoneMonthEvent';
import { PhoneMonthTask } from '../PhoneMonthTask';

/** A day's events and the tasks due on it, as the phone Month lists them. */
export type PhoneMonthItem =
  | CalendarEvent
  | CalendarTaskDayItem<CalendarTaskItem>;

export function MonthDaySheet(props: {
  open: boolean;
  date: Date;
  events: PhoneMonthItem[];
  timeFormat: CalendarTimeFormat;
  tasks: CalendarTaskRowActions;
  onOpenChange: (open: boolean) => void;
  onFinalFocus?: (event: Event) => void;
  onCreate: () => void;
  onSelect: (
    event: CalendarEvent,
    element: HTMLElement,
    keyboard?: boolean
  ) => void;
  onOpenTask: (task: CalendarTaskItem) => void;
  ref: (element: HTMLDivElement) => void;
}) {
  return (
    <MobileDrawer
      open={props.open}
      onOpenChange={props.onOpenChange}
      restoreFocus
      onFinalFocus={props.onFinalFocus}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          opaque
          aria-label={t('calendar.dayEvents')}
          maxHeight={80}
          targetHeight={50}
          ref={props.ref}
        >
          <MobileDrawer.Handle class="pb-1" />
          <div class="flex shrink-0 items-center justify-between gap-3 px-6 pb-4">
            <MobileDrawer.Title class="min-w-0 truncate text-xl font-semibold">
              {props.date.toLocaleDateString(formatLocale(), {
                weekday: 'short',
                month: 'long',
                day: 'numeric',
              })}
            </MobileDrawer.Title>
            <Button
              variant="secondary"
              size="icon-lg"
              class="shrink-0"
              aria-label={t('calendar.createOnDay')}
              onClick={props.onCreate}
            >
              <PlusIcon class="size-5" />
            </Button>
          </div>
          <MobileDrawer.ScrollBody class="gap-2 px-6">
            <For
              each={props.events}
              fallback={
                <p class="px-3 py-4 text-sm text-ink-muted">
                  {t('calendar.agendaNoEvents')}
                </p>
              }
            >
              {(item) => (
                <Show
                  when={isTaskDayItem(item) ? item.task : undefined}
                  fallback={
                    <Show when={isTaskDayItem(item) ? undefined : item}>
                      {(event) => (
                        <PhoneMonthEvent
                          event={event()}
                          timeFormat={props.timeFormat}
                          onSelect={props.onSelect}
                        />
                      )}
                    </Show>
                  }
                >
                  {(task) => (
                    <PhoneMonthTask
                      task={task()}
                      actions={props.tasks}
                      onOpen={props.onOpenTask}
                    />
                  )}
                </Show>
              )}
            </For>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
