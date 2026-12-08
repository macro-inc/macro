import { DesktopCalendarTime } from '@app/components/date-time-range/DesktopCalendarTime';
import {
  dayOffsetBetween,
  dayTimeOptions,
  endTimeOptions,
  formatDuration,
  selectedTimeOptionId,
} from '@app/components/date-time-range/time-options';
import { WhenMonth } from '@app/features/calendar/components/composer/when/WhenMonth';
import { WhenTimeOptions } from '@app/features/calendar/components/composer/when/WhenTimeOptions';
import type { SessionDetailsProps } from '@app/features/calendar/components/sessions/SessionDetails';
import { TaskCheck } from '@app/features/calendar/components/tasks/TaskCheck';
import {
  changeSessionDay,
  changeSessionDuration,
  changeSessionEnd,
  changeSessionStart,
  PHONE_SESSION_DURATION_PRESETS,
  type SessionEditField,
  type SessionTimeSpan,
  sameSessionSpan,
  sessionDurationMinutes,
  sessionLocalDate,
  sessionLocalDateTime,
  sessionLocalTime,
} from '@app/features/calendar/core/session-edit';
import { whenDateLabel } from '@app/features/calendar/core/when-summary';
import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { formatClock } from '@app/features/time-tracking/core/timer-clock';
import { formatLocale, t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import StopIcon from '@icon/system/fill/stop-fill.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CalendarBlankIcon from '@icon/system/regular/calendar-blank.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';

type ActivePicker = 'day' | 'start' | 'end';

function MobileSessionDetailsBody(props: SessionDetailsProps) {
  const title = () => props.block.task?.title || t('calendar.untitledTask');
  const [activePicker, setActivePicker] = createSignal<ActivePicker>();
  let resetTimeInput: (() => void) | undefined;

  const startDate = () => sessionLocalDate(props.block.start);
  const startTime = () => sessionLocalTime(props.block.start);
  const endTime = () => sessionLocalTime(props.block.end);
  const startDateTime = () => sessionLocalDateTime(props.block.start);
  const endDateTime = () => sessionLocalDateTime(props.block.end);
  const durationMinutes = () =>
    sessionDurationMinutes(props.block.start, props.block.end);
  const canEditTime = () =>
    props.block.movable && props.onChangeTime !== undefined;

  const commit = (
    next: SessionTimeSpan | undefined,
    field: SessionEditField
  ) => {
    if (!next || !props.onChangeTime) return;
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
    <div class="flex min-w-0 flex-col gap-4">
      <div class="flex min-w-0 items-center gap-2.5">
        <Show when={props.block.task}>
          {(task) => (
            <TaskCheck
              title={title()}
              statusId={task().statusId}
              completed={task().completed}
              canComplete={props.canComplete ?? false}
              onComplete={() => props.onComplete?.()}
              class="size-4.5"
            />
          )}
        </Show>
        <span class="min-w-0 flex-1 text-base font-semibold text-ink wrap-anywhere">
          {title()}
        </span>
        <Show when={props.block.task}>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => props.onOpenTask()}
          >
            {t('calendar.sessionOpenTask')}
            <ArrowUpRightIcon aria-hidden="true" class="size-3.5 shrink-0" />
          </Button>
        </Show>
      </div>

      <Show
        when={canEditTime()}
        fallback={
          <span class="text-sm text-ink-muted tabular-nums">{props.when}</span>
        }
      >
        <SheetGroup>
          <SheetRow>
            <div class="flex min-h-11 w-full items-center justify-between gap-2">
              <span class="text-sm text-ink-muted">
                {t('calendar.sessionDayLabel')}
              </span>
              <Button
                variant="value"
                size="sm"
                class="h-9 gap-1.5 rounded-full px-3 text-sm tabular-nums"
                aria-label={t('calendar.sessionEditDay')}
                aria-expanded={activePicker() === 'day'}
                aria-haspopup="grid"
                onClick={() => {
                  if (activePicker() === 'day') closePicker('day');
                  else openPicker('day');
                }}
              >
                <CalendarBlankIcon
                  aria-hidden="true"
                  class="size-4 shrink-0 text-ink-muted"
                />
                <span>{whenDateLabel(startDate(), formatLocale())}</span>
              </Button>
            </div>
          </SheetRow>

          <Show when={activePicker() === 'day'}>
            <div class="px-3 pb-2">
              <WhenMonth
                weekStartsOn={props.weekStartsOn}
                size="phone"
                value={props.block.start}
                onChange={(date) => {
                  commit(
                    changeSessionDay(props.block.start, props.block.end, date),
                    'day'
                  );
                  closePicker('day');
                }}
              />
            </div>
          </Show>

          <SheetRow>
            <div class="flex min-h-11 w-full flex-wrap items-center justify-between gap-2">
              <span class="text-sm text-ink-muted">
                {t('calendar.sessionTimeLabel')}
              </span>
              <div class="flex items-center gap-1.5">
                <DesktopCalendarTime
                  label={t('calendar.sessionStartTime')}
                  value={startTime()}
                  format={props.timeFormat}
                  options={dayTimeOptions(props.timeFormat)}
                  selectedId={selectedTimeOptionId(startTime(), 0)}
                  open={activePicker() === 'start'}
                  compact
                  class="h-9 w-27.5 flex-none rounded-full text-base"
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
                  options={endTimeOptions(startTime(), props.timeFormat)}
                  selectedId={selectedTimeOptionId(
                    endTime(),
                    dayOffsetBetween(startDateTime(), endDateTime())
                  )}
                  open={activePicker() === 'end'}
                  compact
                  class="h-9 w-27.5 flex-none rounded-full text-base"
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
            </div>
          </SheetRow>

          <SheetRow>
            <div
              role="group"
              aria-label={t('calendar.sessionDurationLabel')}
              class="grid w-full grid-cols-4 gap-1.5 py-1"
            >
              <For each={PHONE_SESSION_DURATION_PRESETS}>
                {(minutes) => {
                  const active = () => durationMinutes() === minutes;
                  return (
                    <Button
                      variant={active() ? 'secondary' : 'ghost'}
                      size="sm"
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
          </SheetRow>
        </SheetGroup>
      </Show>

      <Show when={props.block.kind !== 'logged'}>
        <div class="flex flex-wrap items-center gap-2">
          <Switch>
            <Match when={props.timerSeconds !== undefined}>
              <Button
                variant="secondary"
                size="md"
                class="flex-1"
                disabled={props.timerDisabled}
                aria-label={t('timeTracking.stopTimerCount', {
                  count: formatClock(props.timerSeconds ?? 0),
                })}
                onClick={() => props.onStopTimer()}
              >
                <StopIcon class="size-3.5 shrink-0" />
                <TimerCount compact seconds={props.timerSeconds ?? 0} />
              </Button>
            </Match>
            <Match when={props.timerSeconds === undefined}>
              <Button
                variant="secondary"
                size="md"
                class="flex-1"
                disabled={props.startDisabled}
                onClick={() => props.onStartTimer()}
              >
                <PlayIcon class="size-3.5 shrink-0" />
                {t('timeTracking.startTimer')}
              </Button>
            </Match>
          </Switch>
          <Show when={props.logLabel}>
            {(label) => (
              <Button
                variant="secondary"
                size="md"
                onClick={() => props.onLog()}
              >
                {label()}
              </Button>
            )}
          </Show>
          <Button variant="ghost" size="md" onClick={() => props.onRemove()}>
            <TrashIcon class="size-4 shrink-0" />
            {t('calendar.removeSession')}
          </Button>
        </div>
      </Show>
    </div>
  );
}

/** A block's details and inline time editor in a bottom sheet on touch devices. */
export function SessionDetailsSheet(
  props: SessionDetailsProps & {
    title: string;
    onClose: () => void;
  }
) {
  return (
    <MobileDrawer
      side="bottom"
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      preventScroll={false}
      preventScrollbarShift={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content aria-label={props.title} class="overflow-hidden">
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.ScrollBody class="px-4 pb-6">
            <MobileSessionDetailsBody {...props} />
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
