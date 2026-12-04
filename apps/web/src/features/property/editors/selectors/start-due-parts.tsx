import { formatLocale } from '@app/lib/i18n';
import { cn } from '@ui';
import { Calendar } from '@ui/components/Calendar';
import { addDays, startOfDay } from 'date-fns';
import { type Component, Show } from 'solid-js';
import type { DateField, StartDue } from '../../utils/start-due';

/** A row of a Start Date or Due Date picker that does something when picked. */
export type PickerAction = {
  id: string;
  label: string;
  /** Text on the right, only when the label does not already say it. */
  detail?: string;
  icon?: Component<{ class?: string }>;
  run: () => void;
};

/** `Thu, Nov 26`, the year added when it is not the current one. */
export function weekdayAndDay(date: Date, now = new Date()): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  }).format(date);
}

function RowContent(props: { action: PickerAction }) {
  return (
    <>
      <span class="flex min-w-0 items-center gap-2">
        <Show when={props.action.icon}>
          {(icon) => {
            const Icon = icon();
            return <Icon class="size-4 shrink-0 text-ink-muted" />;
          }}
        </Show>
        <span class="truncate">{props.action.label}</span>
      </span>
      <Show when={props.action.detail}>
        <span class="shrink-0 text-xs text-ink-muted">
          {props.action.detail}
        </span>
      </Show>
    </>
  );
}

/** A row of the list the arrows walk, highlighted while it is the one Enter picks. */
export function PickerOption(props: {
  id: string;
  action: PickerAction;
  index: number;
  highlighted: boolean;
  onHover: () => void;
}) {
  return (
    <div
      id={props.id}
      role="option"
      aria-selected={props.highlighted}
      data-row-index={props.index}
      class={cn(
        'flex w-full items-center justify-between gap-1.5 rounded-lg p-1.5 px-2 text-left text-ink touch:min-h-12',
        props.highlighted && 'bg-hover'
      )}
      onClick={() => props.action.run()}
      onMouseMove={props.onHover}
    >
      <RowContent action={props.action} />
    </div>
  );
}

/** A row below a list the arrows walk, picked by pointer or Tab. */
export function PickerButton(props: { action: PickerAction }) {
  return (
    <button
      type="button"
      class="flex w-full items-center justify-between gap-1.5 rounded-lg p-1.5 px-2 text-left text-ink not-touch:hover:bg-hover touch:min-h-12"
      onClick={() => props.action.run()}
    >
      <RowContent action={props.action} />
    </button>
  );
}

/**
 * The month calendar for `field`: its own date filled, and the span to the
 * other date tinted and ending on it. A click picks a day; a click on the
 * filled day picks it again.
 */
/** Moves focus onto the calendar's focusable day, so the arrows walk the days. */
export function focusCalendarDay(calendar: HTMLElement | undefined) {
  calendar
    ?.querySelector<HTMLElement>('[role="gridcell"][tabindex="0"]')
    ?.focus();
}

export function StartDueCalendar(props: {
  dates: StartDue;
  field: DateField;
  onPick: (day: Date) => void;
}) {
  const range = () => {
    const first = props.dates.start ?? props.dates.due;
    const last = props.dates.due ?? props.dates.start;
    if (!first || !last) return undefined;
    return { start: startOfDay(first), end: addDays(startOfDay(last), 1) };
  };
  const value = () => props.dates[props.field] ?? undefined;
  const anchor = () =>
    props.dates[props.field] ??
    props.dates.start ??
    props.dates.due ??
    new Date();
  return (
    <Calendar
      class="px-1.5 pb-1.5"
      value={value()}
      initialMonth={anchor()}
      initialFocusedDay={anchor()}
      highlightedRange={range()}
      onValueChange={(day) => {
        const picked = day ?? value();
        if (picked) props.onPick(picked);
      }}
    />
  );
}
