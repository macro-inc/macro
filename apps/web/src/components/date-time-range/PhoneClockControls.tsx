import { formatLocale } from '@app/lib/i18n';
import { Button } from '@ui';
import { createUniqueId } from 'solid-js';
import type { ClockFormat } from './clock-format';
import { mobileClockValue } from './mobile-clock-value';
import { TimeWheel, type TimeWheelProps } from './TimeWheel';

export function PhoneClockPill(props: {
  label: string;
  value: string;
  format?: ClockFormat;
  controls: string;
  endpoint?: 'start' | 'end';
  expanded: boolean;
  disabled?: boolean;
  onClick: (button: HTMLButtonElement) => void;
}) {
  const valueId = createUniqueId();
  const display = () =>
    mobileClockValue(props.value, props.format, formatLocale());
  return (
    <Button
      variant="value"
      size="md"
      class="h-9 min-h-0 w-[110px] justify-start px-3 py-0 text-base font-normal"
      data-phone-time-control={props.endpoint}
      aria-label={props.label}
      aria-expanded={props.expanded}
      aria-controls={props.controls}
      aria-describedby={valueId}
      disabled={props.disabled}
      onClick={(event) => props.onClick(event.currentTarget)}
    >
      <span id={valueId} class="flex w-full justify-between">
        <span>{display().time}</span>
        <span>{display().meridiem}</span>
      </span>
    </Button>
  );
}

export function PhoneClockWheels(props: TimeWheelProps) {
  return (
    <div data-phone-time-wheels="">
      <TimeWheel {...props} />
    </div>
  );
}
