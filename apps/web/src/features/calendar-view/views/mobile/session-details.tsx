import {
  PhoneClockPill,
  PhoneClockWheels,
} from '@app/components/date-time-range/PhoneClockControls';
import {
  dayOffsetBetween,
  formatDuration,
  parseTimeValue,
  timeValue,
} from '@app/components/date-time-range/time-options';
import { WhenMonth } from '@app/features/calendar/components/composer/when/WhenMonth';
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
import { toast } from '@core/component/Toast/Toast';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import StopIcon from '@icon/system/fill/stop-fill.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CalendarBlankIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button } from '@ui';
import {
  type Accessor,
  createSignal,
  createUniqueId,
  For,
  Match,
  Show,
  Switch,
} from 'solid-js';

type ActivePicker = 'day' | 'start' | 'end';

const LAST_MINUTE_OF_DAY = 24 * 60 - 1;

function MobileSessionDetailsBody(
  props: SessionDetailsProps & {
    activePicker: Accessor<ActivePicker | undefined>;
    setActivePicker: (next: ActivePicker | undefined) => void;
    onTriggerRef: (
      picker: ActivePicker,
      element: HTMLButtonElement | undefined
    ) => void;
  }
) {
  const title = () => props.block.task?.title || t('calendar.untitledTask');
  const startWheelsId = createUniqueId();
  const endWheelsId = createUniqueId();

  const startDate = () => sessionLocalDate(props.block.start);
  const startTime = () => sessionLocalTime(props.block.start);
  const endTime = () => sessionLocalTime(props.block.end);
  const startDateTime = () => sessionLocalDateTime(props.block.start);
  const endDateTime = () => sessionLocalDateTime(props.block.end);
  const dayLabel = () => whenDateLabel(startDate(), formatLocale());
  const durationMinutes = () =>
    sessionDurationMinutes(props.block.start, props.block.end);
  const canEditTime = () =>
    props.block.movable && props.onChangeTime !== undefined;
  const startMinutes = () => parseTimeValue(startTime()) ?? 0;
  const endDayOffset = (): 0 | 1 =>
    dayOffsetBetween(startDateTime(), endDateTime()) > 0 ? 1 : 0;
  const canEndSameDay = () => startMinutes() < LAST_MINUTE_OF_DAY;
  const endMinMinutes = () =>
    endDayOffset() === 0 ? Math.min(LAST_MINUTE_OF_DAY, startMinutes() + 1) : 0;
  const endMaxMinutes = () =>
    endDayOffset() === 0 ? LAST_MINUTE_OF_DAY : startMinutes();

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

  const togglePicker = (picker: ActivePicker) => {
    props.setActivePicker(props.activePicker() === picker ? undefined : picker);
  };

  const switchEndDay = (dayOffset: 0 | 1) => {
    if (dayOffset === endDayOffset()) return;
    const currentEndMinutes = parseTimeValue(endTime()) ?? 0;
    const targetMinutes =
      dayOffset === 0
        ? Math.max(
            Math.min(LAST_MINUTE_OF_DAY, startMinutes() + 1),
            currentEndMinutes
          )
        : Math.min(startMinutes(), currentEndMinutes);
    commit(
      changeSessionEnd(props.block.start, {
        value: timeValue(targetMinutes),
        dayOffset,
      }),
      'end'
    );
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
          <SheetRow icon={<CalendarBlankIcon class="size-[18px]" />}>
            <div class="flex min-h-11 w-full items-center justify-between gap-2">
              <span class="text-sm text-ink-muted">
                {t('calendar.sessionDayLabel')}
              </span>
              <Button
                ref={(element) => props.onTriggerRef('day', element)}
                variant="value"
                size="md"
                class="rounded-full px-3 text-base tabular-nums"
                aria-label={`${t('calendar.sessionEditDay')}: ${dayLabel()}`}
                aria-expanded={props.activePicker() === 'day'}
                aria-haspopup="grid"
                onClick={() => togglePicker('day')}
              >
                {dayLabel()}
              </Button>
            </div>
          </SheetRow>

          <Show when={props.activePicker() === 'day'}>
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
                  props.setActivePicker(undefined);
                }}
              />
            </div>
          </Show>

          <SheetRow icon={<ClockIcon class="size-[18px]" />}>
            <div class="flex min-h-11 w-full flex-wrap items-center justify-between gap-2">
              <span class="text-sm text-ink-muted">
                {t('calendar.sessionTimeLabel')}
              </span>
              <div class="flex items-center gap-1.5">
                <PhoneClockPill
                  label={t('calendar.sessionStartTime')}
                  value={startTime()}
                  format={props.timeFormat}
                  controls={startWheelsId}
                  endpoint="start"
                  expanded={props.activePicker() === 'start'}
                  onClick={(button) => {
                    props.onTriggerRef('start', button);
                    togglePicker('start');
                  }}
                />
                <ArrowRightIcon
                  aria-hidden="true"
                  class="size-3.5 shrink-0 text-ink-muted"
                />
                <PhoneClockPill
                  label={t('calendar.sessionEndTime')}
                  value={endTime()}
                  format={props.timeFormat}
                  controls={endWheelsId}
                  endpoint="end"
                  expanded={props.activePicker() === 'end'}
                  onClick={(button) => {
                    props.onTriggerRef('end', button);
                    togglePicker('end');
                  }}
                />
              </div>
            </div>
          </SheetRow>

          <Show when={props.activePicker() === 'start'}>
            <div id={startWheelsId} class="px-3 pb-2">
              <PhoneClockWheels
                label={t('calendar.sessionStartTime')}
                value={startTime()}
                format={props.timeFormat}
                onChange={(time) =>
                  commit(
                    changeSessionStart(
                      props.block.start,
                      props.block.end,
                      time
                    ),
                    'start'
                  )
                }
              />
            </div>
          </Show>

          <Show when={props.activePicker() === 'end'}>
            <div id={endWheelsId} class="flex flex-col gap-2 px-3 pb-2">
              <div class="grid grid-cols-2 gap-1.5">
                <Button
                  variant={endDayOffset() === 0 ? 'secondary' : 'ghost'}
                  size="sm"
                  disabled={!canEndSameDay()}
                  aria-pressed={endDayOffset() === 0}
                  onClick={() => switchEndDay(0)}
                >
                  {t('calendar.sessionSameDay')}
                </Button>
                <Button
                  variant={endDayOffset() === 1 ? 'secondary' : 'ghost'}
                  size="sm"
                  aria-pressed={endDayOffset() === 1}
                  onClick={() => switchEndDay(1)}
                >
                  {t('calendar.sessionNextDay')}
                </Button>
              </div>
              <PhoneClockWheels
                label={t('calendar.sessionEndTime')}
                value={endTime()}
                format={props.timeFormat}
                duration={formatDuration(durationMinutes())}
                minMinutes={endMinMinutes()}
                maxMinutes={endMaxMinutes()}
                onChange={(time) =>
                  commit(
                    changeSessionEnd(props.block.start, {
                      value: time,
                      dayOffset: endDayOffset(),
                    }),
                    'end'
                  )
                }
              />
            </div>
          </Show>

          <div class="px-3 py-2">
            <div
              role="group"
              aria-label={t('calendar.sessionDurationLabel')}
              class="grid w-full grid-cols-4 gap-1.5"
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
          </div>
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
  const [activePicker, setActivePicker] = createSignal<ActivePicker>();
  const triggers: Partial<Record<ActivePicker, HTMLButtonElement>> = {};

  const closePickerOnEscape = (event: KeyboardEvent) => {
    const current = activePicker();
    if (event.key !== 'Escape' || !current) return;
    event.preventDefault();
    event.stopPropagation();
    setActivePicker(undefined);
    triggers[current]?.focus({ preventScroll: true });
  };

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
        <MobileDrawer.Content
          aria-label={props.title}
          class="overflow-hidden"
          onKeyDown={closePickerOnEscape}
        >
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.ScrollBody class="px-4 pb-6">
            <MobileSessionDetailsBody
              {...props}
              activePicker={activePicker}
              setActivePicker={setActivePicker}
              onTriggerRef={(picker, element) => {
                triggers[picker] = element;
              }}
            />
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
