import { DesktopCalendarTime } from '@app/components/date-time-range/DesktopCalendarTime';
import {
  PhoneClockPill,
  PhoneClockWheels,
} from '@app/components/date-time-range/PhoneClockControls';
import {
  dayTimeOptions,
  formatTimeValue,
  parseTimeValue,
  selectedTimeOptionId,
} from '@app/components/date-time-range/time-options';
import { createSignal, createUniqueId, Show } from 'solid-js';
import type { CalendarTimeFormat } from '../types';
import { AVAILABILITY_TIME_BOUNDS } from './availability';

export type AvailabilityEdge = 'start' | 'end';

export interface AvailabilityTimeSettingsProps {
  startTime: string;
  endTime: string;
  format: CalendarTimeFormat;
  onStartChange: (value: string) => void;
  onEndChange: (value: string) => void;
}

function availabilityClockOptions(
  edge: AvailabilityEdge,
  value: string,
  format: CalendarTimeFormat
) {
  const { min, max } = AVAILABILITY_TIME_BOUNDS[edge];
  const options = dayTimeOptions(format).filter((option) => {
    const minutes = parseTimeValue(option.value);
    return minutes !== undefined && minutes >= min && minutes <= max;
  });
  // Keep a stored off-step or legacy value visible; new picks still use the bounds.
  if (
    !options.some((option) => option.value === value) &&
    parseTimeValue(value) !== undefined
  ) {
    options.push({
      id: selectedTimeOptionId(value),
      value,
      label: formatTimeValue(value, format) ?? value,
      dayOffset: 0,
    });
    options.sort((left, right) => left.value.localeCompare(right.value));
  }
  return options;
}

function withinAvailabilityClockBounds(edge: AvailabilityEdge, value: string) {
  const minutes = parseTimeValue(value);
  const { min, max } = AVAILABILITY_TIME_BOUNDS[edge];
  return minutes !== undefined && minutes >= min && minutes <= max;
}

export function AvailabilityDesktopTime(props: {
  edge: AvailabilityEdge;
  label: string;
  value: string;
  format: CalendarTimeFormat;
  onChange: (value: string) => void;
}) {
  const [open, setOpen] = createSignal(false);
  const options = () =>
    availabilityClockOptions(props.edge, props.value, props.format);
  return (
    <DesktopCalendarTime
      label={props.label}
      value={props.value}
      format={props.format}
      options={options()}
      selectedId={selectedTimeOptionId(props.value)}
      open={open()}
      onOpen={() => setOpen(true)}
      onClose={() => setOpen(false)}
      onChange={(option) => {
        if (withinAvailabilityClockBounds(props.edge, option.value))
          props.onChange(option.value);
      }}
    />
  );
}

export function AvailabilityPhoneTime(props: {
  edge: AvailabilityEdge;
  label: string;
  value: string;
  format: CalendarTimeFormat;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChange: (value: string) => void;
  /** Names the wheels in English, on a page that isn't translated yet. */
  english?: boolean;
}) {
  const id = createUniqueId();
  let trigger: HTMLButtonElement | undefined;
  const close = () => {
    props.onOpenChange(false);
    trigger?.focus({ preventScroll: true });
  };
  return (
    <div
      class="px-4 py-2"
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || !props.open) return;
        event.preventDefault();
        event.stopPropagation();
        close();
      }}
    >
      <div class="flex min-h-10 items-center justify-between gap-3">
        <span class="text-base">{props.label}</span>
        <PhoneClockPill
          label={props.label}
          value={props.value}
          format={props.format}
          controls={id}
          expanded={props.open}
          onClick={(button) => {
            trigger = button;
            props.onOpenChange(!props.open);
          }}
        />
      </div>
      <Show when={props.open}>
        <div id={id} class="pb-2 pl-[42px] pr-3">
          <PhoneClockWheels
            label={props.label}
            value={props.value}
            format={props.format}
            minMinutes={AVAILABILITY_TIME_BOUNDS[props.edge].min}
            maxMinutes={AVAILABILITY_TIME_BOUNDS[props.edge].max}
            onChange={(value) => {
              if (withinAvailabilityClockBounds(props.edge, value))
                props.onChange(value);
            }}
            english={props.english}
          />
        </div>
      </Show>
    </div>
  );
}
