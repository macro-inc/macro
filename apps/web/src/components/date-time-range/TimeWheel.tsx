import { formatLocale, inEnglishWhen, t } from '@app/lib/i18n';
import { createMemo, Show } from 'solid-js';
import {
  WheelColumn,
  WheelPicker,
} from '../app/mobile/wheel-picker/WheelPicker';
import type { ClockFormat } from './clock-format';
import { mobileClockValue } from './mobile-clock-value';
import { parseTimeValue, timeValue } from './time-options';
import {
  timeFromWheelParts,
  timeWheelHours,
  timeWheelMinutes,
  timeWheelParts,
} from './time-wheel';

export interface TimeWheelProps {
  value: string;
  onChange: (time: string) => void;
  format?: ClockFormat;
  disabled?: boolean;
  duration?: string;
  label: string;
  minMinutes?: number;
  maxMinutes?: number;
  /** Names the columns in English, for a surface not translated yet. */
  english?: boolean;
}

/** Locale-aware clock columns; the caller owns dates and the supported clock range. */
export function TimeWheel(props: TimeWheelProps) {
  const twelveHour = createMemo(() =>
    props.format
      ? props.format === '12-hour'
      : new Intl.DateTimeFormat(formatLocale(), {
          hour: 'numeric',
        }).resolvedOptions().hour12 === true
  );
  const minimum = () => props.minMinutes ?? 0;
  const maximum = () => props.maxMinutes ?? 24 * 60 - 1;
  const hour = createMemo(() => Number(props.value.slice(0, 2)));
  const minute = createMemo(() => Number(props.value.slice(3, 5)));
  const period = createMemo(() => (hour() < 12 ? 'am' : 'pm'));
  const hours = createMemo(() => {
    const current = hour();
    return timeWheelHours(twelveHour()).filter(({ value }) => {
      const start = Number(value) * 60;
      return (
        (start <= maximum() && start + 59 >= minimum()) ||
        Number(value) === current
      );
    });
  });
  const minutes = createMemo(() =>
    timeWheelMinutes(minute()).filter(({ value }) => {
      const selected = hour() * 60 + Number(value);
      return (
        (selected >= minimum() && selected <= maximum()) ||
        Number(value) === minute()
      );
    })
  );
  const parts = () => timeWheelParts(props.value);
  const periods = createMemo(() =>
    ['am', 'pm']
      .filter((value) => {
        const start = value === 'am' ? 0 : 12 * 60;
        return (
          (start <= maximum() && start + 12 * 60 - 1 >= minimum()) ||
          value === period()
        );
      })
      .map((value) => ({
        value,
        label: mobileClockValue(
          value === 'am' ? '01:00' : '13:00',
          '12-hour',
          formatLocale()
        ).meridiem,
      }))
  );
  const change = (field: 'hour' | 'minute' | 'period', value: string) => {
    if (props.disabled) return;
    const next = { ...parts(), [field]: value };
    if (field === 'hour') next.period = Number(value) < 12 ? 'am' : 'pm';
    const minutes = parseTimeValue(timeFromWheelParts(next, twelveHour()));
    if (minutes === undefined) return;
    props.onChange(
      timeValue(Math.min(maximum(), Math.max(minimum(), minutes)))
    );
  };
  return (
    <WheelPicker label={props.label} trailingLabel={props.duration}>
      <WheelColumn
        label={inEnglishWhen(props.english, () => t('calendar.wheelHour'))}
        width={64}
        loop={hours().length > 1}
        options={hours()}
        value={parts().hour}
        disabled={props.disabled}
        onChange={(value) => change('hour', value)}
      />
      <WheelColumn
        label={inEnglishWhen(props.english, () => t('calendar.wheelMinute'))}
        width={64}
        loop={minutes().length > 1}
        options={minutes()}
        value={parts().minute}
        disabled={props.disabled}
        onChange={(value) => change('minute', value)}
      />
      <Show when={twelveHour()}>
        <WheelColumn
          label={inEnglishWhen(props.english, () => t('calendar.wheelPeriod'))}
          width={64}
          options={periods()}
          value={parts().period}
          disabled={props.disabled}
          onChange={(value) => change('period', value)}
        />
      </Show>
    </WheelPicker>
  );
}
