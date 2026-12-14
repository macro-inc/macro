import { DesktopCalendarTime } from '@app/components/date-time-range/DesktopCalendarTime';
import {
  dayOffsetBetween,
  dayTimeOptions,
  selectedTimeOptionId,
} from '@app/components/date-time-range/time-options';
import { formatLocale, t } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { toast } from '@core/component/Toast/Toast';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Popover } from '@kobalte/core/popover';
import { Button, MenuLayer } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import type { CalendarSessionBlock } from '../../core/calendar-session';
import {
  changeSessionDay,
  changeSessionDuration,
  changeSessionEnd,
  changeSessionStart,
  type SessionEditField,
  type SessionTimeSpan,
  sameSessionSpan,
  sessionDurationMinutes,
  sessionEndTimeOptions,
  sessionLocalDate,
  sessionLocalDateTime,
  sessionLocalTime,
} from '../../core/session-edit';
import { whenDateLabel } from '../../core/when-summary';
import type { CalendarTimeFormat, CalendarWeekStart } from '../../types';
import { closeMenuWithoutCreatingEvent } from '../../utils/open-event-outside-press';
import { WhenMonth } from '../composer/when/WhenMonth';
import { WhenTimeOptions } from '../composer/when/WhenTimeOptions';
import { TaskCardField, TaskCardHeader } from '../tasks/TaskCard';
import {
  SessionActions,
  SessionDuration,
  SessionEndDay,
  SessionReadOnlySchedule,
  sessionHeading,
} from './session-details-parts';

export interface SessionDetailsProps {
  block: CalendarSessionBlock;
  when: string;
  timeFormat: CalendarTimeFormat;
  weekStartsOn?: CalendarWeekStart;
  /** The running timer's count while it times this block's task. */
  timerSeconds: number | undefined;
  timerDisabled: boolean;
  startDisabled: boolean;
  /** The missed block's Log action, named for its length. */
  logLabel: string | undefined;
  canComplete?: boolean;
  onComplete?: () => void;
  onOpenTask: () => void;
  /** Instant-save handler for manual time edits on a movable planned block. */
  onChangeTime?: (next: SessionTimeSpan, field: SessionEditField) => void;
  onStartTimer: () => void;
  onStopTimer: () => void;
  onLog: () => void;
  onRemove: () => void;
  onClose?: () => void;
}

type ActivePicker = 'day' | 'start' | 'end';

/**
 * A block's details and inline time editor on desktop: clickable title to
 * open the task, inline date/start/end and duration chips that save on pick,
 * Start/Stop timer, Log (if missed), and Remove.
 */
export function SessionDetails(props: SessionDetailsProps) {
  const [activePicker, setActivePicker] = createSignal<ActivePicker>();
  let dayAnchor: HTMLDivElement | undefined;
  let dayTrigger: HTMLButtonElement | undefined;
  let resetTimeInput: (() => void) | undefined;

  const startDate = () => sessionLocalDate(props.block.start);
  const startTime = () => sessionLocalTime(props.block.start);
  const endTime = () => sessionLocalTime(props.block.end);
  const startDateTime = () => sessionLocalDateTime(props.block.start);
  const endDateTime = () => sessionLocalDateTime(props.block.end);
  const dayLabel = () => whenDateLabel(startDate(), formatLocale());
  const startOptions = createMemo(() => dayTimeOptions(props.timeFormat));
  const endOptions = createMemo(() =>
    sessionEndTimeOptions(props.block.start, props.timeFormat)
  );
  const durationMinutes = () =>
    sessionDurationMinutes(props.block.start, props.block.end);
  const canEditTime = () =>
    props.block.movable && props.onChangeTime !== undefined;

  const commit = (
    next: SessionTimeSpan | undefined,
    field: SessionEditField
  ) => {
    if (!props.onChangeTime) return;
    if (!next) {
      toast.failure(t('calendar.sessionTimeUnavailable'));
      return;
    }
    if (
      sameSessionSpan({ start: props.block.start, end: props.block.end }, next)
    )
      return;
    props.onChangeTime(next, field);
  };

  const openPicker = (picker: ActivePicker, reset?: () => void) => {
    if (activePicker() !== picker) resetTimeInput?.();
    resetTimeInput = reset;
    setActivePicker(picker);
  };

  const closePicker = (picker?: ActivePicker) => {
    if (picker && activePicker() !== picker) return;
    resetTimeInput = undefined;
    setActivePicker(undefined);
  };

  return (
    <div class="flex min-w-0 flex-col gap-3">
      <TaskCardHeader
        heading={sessionHeading(props)}
        task={props.block.task}
        canComplete={props.canComplete}
        onComplete={props.onComplete}
        onOpen={props.onOpenTask}
        onClose={props.onClose}
      />

      <Show
        when={canEditTime()}
        fallback={<SessionReadOnlySchedule {...props} />}
      >
        <div class="flex flex-col gap-1">
          <TaskCardField label={t('calendar.sessionDayLabel')}>
            <Popover
              open={activePicker() === 'day'}
              onOpenChange={(open) => {
                if (!open) closePicker('day');
              }}
              anchorRef={() => dayAnchor}
              placement="bottom-start"
              gutter={4}
            >
              <div ref={dayAnchor}>
                <Button
                  ref={dayTrigger}
                  variant="value"
                  size="md"
                  class="gap-1.5 tabular-nums"
                  aria-label={`${t('calendar.sessionEditDay')}: ${dayLabel()}`}
                  aria-expanded={activePicker() === 'day'}
                  aria-haspopup="grid"
                  onClick={() => {
                    if (activePicker() === 'day') closePicker('day');
                    else openPicker('day');
                  }}
                >
                  <span>{dayLabel()}</span>
                  <CaretDownIcon
                    aria-hidden="true"
                    class="size-3.5 shrink-0 text-ink-muted"
                  />
                </Button>
              </div>
              <Show when={activePicker() === 'day'}>
                <ScopedPortal scope="local">
                  <MenuLayer>
                    <Popover.Content
                      class="menu-surface z-action-menu rounded-xl p-2 outline-none"
                      onPointerDownOutside={closeMenuWithoutCreatingEvent}
                      onEscapeKeyDown={(event) => {
                        event.preventDefault();
                        event.stopPropagation();
                        closePicker('day');
                        dayTrigger?.focus({ preventScroll: true });
                      }}
                    >
                      <Popover.Title class="sr-only">
                        {t('common.chooseDateRange')}
                      </Popover.Title>
                      <WhenMonth
                        weekStartsOn={props.weekStartsOn}
                        size="desktop"
                        value={props.block.start}
                        onChange={(date) => {
                          commit(
                            changeSessionDay(
                              props.block.start,
                              props.block.end,
                              date
                            ),
                            'day'
                          );
                          closePicker('day');
                          dayTrigger?.focus({ preventScroll: true });
                        }}
                      />
                    </Popover.Content>
                  </MenuLayer>
                </ScopedPortal>
              </Show>
            </Popover>
          </TaskCardField>
          <TaskCardField label={t('calendar.sessionStartLabel')}>
            <DesktopCalendarTime
              label={t('calendar.sessionStartTime')}
              value={startTime()}
              format={props.timeFormat}
              options={startOptions()}
              selectedId={selectedTimeOptionId(startTime(), 0)}
              open={activePicker() === 'start'}
              compact
              class="h-8 w-28.5 text-sm"
              onPointerDownOutside={closeMenuWithoutCreatingEvent}
              onOpen={(reset) => openPicker('start', reset)}
              onClose={() => closePicker('start')}
              onChange={(option) =>
                commit(
                  changeSessionStart(
                    props.block.start,
                    props.block.end,
                    option.value
                  ),
                  'start'
                )
              }
              renderOptions={(options) => (
                <WhenTimeOptions {...options} date={startDateTime()} />
              )}
            />
          </TaskCardField>
          <TaskCardField label={t('calendar.sessionEndLabel')}>
            <DesktopCalendarTime
              label={t('calendar.sessionEndTime')}
              value={endTime()}
              format={props.timeFormat}
              options={endOptions()}
              selectedId={selectedTimeOptionId(
                endTime(),
                dayOffsetBetween(startDateTime(), endDateTime())
              )}
              open={activePicker() === 'end'}
              compact
              class="h-8 w-28.5 text-sm"
              onPointerDownOutside={closeMenuWithoutCreatingEvent}
              onOpen={(reset) => openPicker('end', reset)}
              onClose={() => closePicker('end')}
              onChange={(option) =>
                commit(changeSessionEnd(props.block.start, option), 'end')
              }
              renderOptions={(options) => (
                <WhenTimeOptions {...options} date={startDateTime()} />
              )}
            />
            <SessionEndDay start={props.block.start} end={props.block.end} />
          </TaskCardField>
          <TaskCardField label={t('calendar.sessionDurationLabel')}>
            <SessionDuration
              minutes={durationMinutes()}
              onChange={(minutes) =>
                commit(
                  changeSessionDuration(props.block.start, minutes),
                  'duration'
                )
              }
            />
          </TaskCardField>
        </div>
      </Show>

      <SessionActions {...props} />
    </div>
  );
}
