import { DesktopCalendarTime } from '@app/components/date-time-range/DesktopCalendarTime';
import {
  dayOffsetBetween,
  dayTimeOptions,
  formatDuration,
  selectedTimeOptionId,
} from '@app/components/date-time-range/time-options';
import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { formatClock } from '@app/features/time-tracking/core/timer-clock';
import { formatLocale, t } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { toast } from '@core/component/Toast/Toast';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import StopIcon from '@icon/system/fill/stop-fill.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CalendarBlankIcon from '@icon/system/regular/calendar-blank.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Popover } from '@kobalte/core/popover';
import { Button, MenuLayer } from '@ui';
import { createMemo, createSignal, For, Match, Show, Switch } from 'solid-js';
import type { CalendarSessionBlock } from '../../core/calendar-session';
import {
  changeSessionDay,
  changeSessionDuration,
  changeSessionEnd,
  changeSessionStart,
  SESSION_DURATION_PRESETS,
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
import { TaskCheck } from '../tasks/TaskCheck';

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
  const title = () => props.block.task?.title || t('calendar.untitledTask');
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
      <div class="flex min-w-0 items-start gap-2">
        <Show when={props.block.task}>
          {(task) => (
            <TaskCheck
              title={title()}
              statusId={task().statusId}
              completed={task().completed}
              canComplete={props.canComplete ?? false}
              onComplete={() => props.onComplete?.()}
              class="mt-1 size-4"
            />
          )}
        </Show>
        <Button
          variant="ghost"
          appearance="bare"
          class="-ms-1.5 min-w-0 flex-1 justify-start text-left text-ink"
          disabled={!props.block.task}
          onClick={() => props.onOpenTask()}
        >
          <span class="min-w-0 text-sm font-semibold wrap-anywhere">
            {title()}
          </span>
          <ArrowUpRightIcon
            aria-hidden="true"
            class="size-3.5 shrink-0 text-ink-muted"
          />
        </Button>
        <Show when={props.onClose}>
          {(close) => (
            <Button
              variant="ghost"
              size="icon-xs"
              class="-me-1 -mt-0.5 shrink-0 text-ink-muted"
              aria-label={t('common.close')}
              onClick={() => close()()}
            >
              <XIcon class="size-3.5" />
            </Button>
          )}
        </Show>
      </div>

      <Show
        when={canEditTime()}
        fallback={
          <span class="text-xs text-ink-muted tabular-nums">{props.when}</span>
        }
      >
        <div class="flex flex-col gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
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
                  size="sm"
                  class="gap-1.5 px-2.5 text-xs tabular-nums"
                  aria-label={`${t('calendar.sessionEditDay')}: ${dayLabel()}`}
                  aria-expanded={activePicker() === 'day'}
                  aria-haspopup="grid"
                  onClick={() => {
                    if (activePicker() === 'day') closePicker('day');
                    else openPicker('day');
                  }}
                >
                  <CalendarBlankIcon
                    aria-hidden="true"
                    class="size-3.5 shrink-0 text-ink-muted"
                  />
                  <span>{dayLabel()}</span>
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

            <DesktopCalendarTime
              label={t('calendar.sessionStartTime')}
              value={startTime()}
              format={props.timeFormat}
              options={startOptions()}
              selectedId={selectedTimeOptionId(startTime(), 0)}
              open={activePicker() === 'start'}
              compact
              class="h-8 w-23 text-xs"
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

            <ArrowRightIcon
              aria-hidden="true"
              class="size-3.5 shrink-0 text-ink-muted"
            />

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
              class="h-8 w-23 text-xs"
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
          </div>

          <div
            role="group"
            aria-label={t('calendar.sessionDurationLabel')}
            class="flex flex-wrap items-center gap-1"
          >
            <For each={SESSION_DURATION_PRESETS}>
              {(minutes) => {
                const active = () => durationMinutes() === minutes;
                return (
                  <Button
                    variant={active() ? 'secondary' : 'ghost'}
                    size="xs"
                    aria-pressed={active()}
                    class="tabular-nums"
                    onClick={() =>
                      commit(
                        changeSessionDuration(props.block.start, minutes),
                        'duration'
                      )
                    }
                  >
                    {formatDuration(minutes)}
                  </Button>
                );
              }}
            </For>
          </div>
        </div>
      </Show>

      <Show when={props.block.kind !== 'logged'}>
        <div class="flex flex-wrap items-center gap-1.5 border-t border-edge-divider pt-2.5">
          <Switch>
            <Match when={props.timerSeconds !== undefined}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.timerDisabled}
                aria-label={t('timeTracking.stopTimerCount', {
                  count: formatClock(props.timerSeconds ?? 0),
                })}
                onClick={() => props.onStopTimer()}
              >
                <StopIcon class="size-3 shrink-0" />
                <TimerCount compact seconds={props.timerSeconds ?? 0} />
              </Button>
            </Match>
            <Match when={props.timerSeconds === undefined}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.startDisabled}
                onClick={() => props.onStartTimer()}
              >
                <PlayIcon class="size-3 shrink-0" />
                {t('timeTracking.startTimer')}
              </Button>
            </Match>
          </Switch>
          <Show when={props.logLabel}>
            {(label) => (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => props.onLog()}
              >
                {label()}
              </Button>
            )}
          </Show>
          <Button
            variant="ghost"
            size="sm"
            class="ms-auto"
            onClick={() => props.onRemove()}
          >
            <TrashIcon class="size-3.5 shrink-0" />
            {t('calendar.removeSession')}
          </Button>
        </div>
      </Show>
    </div>
  );
}
