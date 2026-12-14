import { formatDuration } from '@app/components/date-time-range/time-options';
import { formatClock } from '@app/features/time-tracking/core/timer-clock';
import { formatLocale, t } from '@app/lib/i18n';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import StopIcon from '@icon/system/fill/stop-fill.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button, Dropdown } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import {
  SESSION_DURATION_PRESETS,
  sessionDurationMinutes,
  sessionLocalDate,
} from '../../core/session-edit';
import { whenDateLabel } from '../../core/when-summary';
import { formatCompactCalendarTime } from '../../utils/time-format';
import { TaskCardField } from '../tasks/TaskCard';
import type { SessionDetailsProps } from './SessionDetails';

export function SessionDuration(props: {
  minutes: number;
  onChange: (minutes: number) => void;
}) {
  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger
        variant="value"
        size="md"
        aria-label={t('calendar.sessionDurationLabel')}
      >
        {formatDuration(props.minutes)}
        <CaretDownIcon class="size-3.5" />
      </Dropdown.Trigger>
      <Dropdown.Content portalScope="local">
        <Dropdown.RadioGroup
          value={String(props.minutes)}
          onChange={(value) => props.onChange(Number(value))}
        >
          <For each={SESSION_DURATION_PRESETS}>
            {(minutes) => (
              <Dropdown.RadioItem closeOnSelect value={String(minutes)}>
                {formatDuration(minutes)}
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      </Dropdown.Content>
    </Dropdown>
  );
}

export function SessionEndDay(props: { start: Date; end: Date }) {
  const differentDay = () =>
    props.start.toDateString() !== props.end.toDateString();
  return (
    <Show when={differentDay()}>
      <span class="text-xs text-ink-muted">
        {whenDateLabel(sessionLocalDate(props.end), formatLocale())}
      </span>
    </Show>
  );
}

export function SessionActions(props: SessionDetailsProps) {
  return (
    <Show when={props.block.kind !== 'logged'}>
      <div class="flex flex-wrap items-center gap-2 border-t border-edge-divider pt-3">
        <Switch>
          <Match when={props.timerSeconds !== undefined}>
            <Button
              variant="primary"
              size="md"
              disabled={props.timerDisabled}
              onClick={props.onStopTimer}
            >
              <StopIcon class="size-3.5 shrink-0" />
              <span class="tabular-nums">
                {t('timeTracking.stopTimerCount', {
                  count: formatClock(props.timerSeconds ?? 0),
                })}
              </span>
            </Button>
          </Match>
          <Match when={props.timerSeconds === undefined && props.block.movable}>
            <Button
              variant="primary"
              size="md"
              disabled={props.startDisabled}
              onClick={props.onStartTimer}
            >
              <PlayIcon class="size-3.5 shrink-0" />
              {t('timeTracking.startTimer')}
            </Button>
          </Match>
        </Switch>
        <Show when={props.timerSeconds === undefined && props.logLabel}>
          {(label) => (
            <Button variant="secondary" size="md" onClick={props.onLog}>
              {label()}
            </Button>
          )}
        </Show>
        <Button
          variant="ghost"
          size="icon-md"
          class="ms-auto"
          aria-label={t('calendar.removePlannedSession')}
          tooltip={t('calendar.removePlannedSession')}
          onClick={props.onRemove}
        >
          <TrashIcon class="size-4" />
        </Button>
      </div>
    </Show>
  );
}

export function sessionHeading(props: SessionDetailsProps): string {
  if (props.block.task?.completed) return t('calendar.completedPlannedTime');
  if (props.timerSeconds !== undefined) return t('calendar.timingPlannedTime');
  return t('calendar.plannedTimeTitle');
}

export function SessionReadOnlySchedule(props: SessionDetailsProps) {
  return (
    <div class="flex flex-col gap-1">
      <TaskCardField label={t('calendar.sessionDayLabel')}>
        {whenDateLabel(sessionLocalDate(props.block.start), formatLocale())}
      </TaskCardField>
      <TaskCardField label={t('calendar.sessionStartLabel')}>
        {formatCompactCalendarTime(props.block.start, props.timeFormat)}
      </TaskCardField>
      <TaskCardField label={t('calendar.sessionEndLabel')}>
        {formatCompactCalendarTime(props.block.end, props.timeFormat)}
        <SessionEndDay start={props.block.start} end={props.block.end} />
      </TaskCardField>
      <TaskCardField label={t('calendar.sessionDurationLabel')}>
        {formatDuration(
          sessionDurationMinutes(props.block.start, props.block.end)
        )}
      </TaskCardField>
    </div>
  );
}
