import {
  dayTimeOptions,
  endTimeOptions,
  matchTypedTime,
  parseTimeValue,
  type TimeOption,
  typedTimeOption,
} from '@app/components/date-time-range/time-options';
import { t } from '@app/lib/i18n';
import { useKeyPressed } from '@core/util/useKeyPressed';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import { useSearchInputFocus } from '@property/utils/focus';
import { cn } from '@ui';
import { addDays, format, isSameDay, startOfDay } from 'date-fns';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  onMount,
  Show,
} from 'solid-js';
import {
  changeDay,
  type DateField,
  pickTime,
  type StartDue,
} from '../../utils/start-due';
import {
  focusCalendarDay,
  PickerButton,
  StartDueCalendar,
  weekdayAndDay,
} from './start-due-parts';

type StartDueTimesProps = {
  dates: StartDue;
  field: DateField;
  hour12: boolean;
  onChange: (dates: StartDue, changed: DateField[]) => void;
  onClose?: () => void;
  fillHeight?: boolean;
  /** Rows after Change day. */
  actions: JSX.Element;
};

/**
 * A Start Date or Due Date picker once its date has a time: clock times,
 * typed or picked, and Change day to move the date to another day at the
 * same time. Due times on a timed start's day count on from the start with
 * the length they give, as a calendar event's end times do. A picked time
 * closes the picker.
 */
export function StartDueTimes(props: StartDueTimesProps) {
  const [query, setQuery] = createSignal('');
  const [showCalendar, setShowCalendar] = createSignal(false);
  // The row the arrows or the pointer moved to, over the typed or current one.
  const [moved, setMoved] = createSignal<string>();
  const keyboardMode = useKeyPressed(100);
  const listId = createUniqueId();
  const optionId = (id: string) => `${listId}-${id}`;
  let input!: HTMLInputElement;
  let list: HTMLDivElement | undefined;
  let calendar: HTMLDivElement | undefined;

  const openCalendar = () => {
    setShowCalendar(true);
    focusCalendarDay(calendar);
  };

  const value = () => props.dates[props.field];

  // The day the listed times fall on, before an option's day offset. An end
  // not set yet takes the other end's day.
  const anchorDay = () => {
    const { start, due } = props.dates;
    if (props.field === 'due' && start && (!due || isSameDay(start, due))) {
      return startOfDay(start);
    }
    const other = props.field === 'start' ? due : start;
    return startOfDay(value() ?? other ?? new Date());
  };

  const options = createMemo<TimeOption[]>(() => {
    const { start, due, wholeDay } = props.dates;
    if (props.field === 'due' && start && (!due || isSameDay(start, due))) {
      // The task date picker isn't translated yet, so its lengths stay English
      // beside its English labels.
      const ends = endTimeOptions(format(start, 'HH:mm'), props.hour12, true);
      // Beside a date without a time there is no length to label times with.
      return wholeDay
        ? ends.map((option) => ({ ...option, detail: undefined }))
        : ends;
    }
    return dayTimeOptions(props.hour12);
  });

  const optionAt = (option: TimeOption) =>
    addDays(anchorDay(), option.dayOffset);

  // An end saved without a time has no current time, only the hour it is held at.
  const currentOption = () => {
    const at = value();
    if (!at || props.dates.wholeDay === props.field) return undefined;
    return options().find(
      (option) =>
        isSameDay(optionAt(option), at) && option.value === format(at, 'HH:mm')
    );
  };

  const typedMatch = () =>
    query().trim() ? matchTypedTime(options(), query()) : undefined;
  const highlighted = () => moved() ?? typedMatch()?.id ?? currentOption()?.id;
  const activeOptionId = () => {
    const id = highlighted();
    return id && !showCalendar() ? optionId(id) : undefined;
  };

  const typeQuery = (text: string) => {
    setQuery(text);
    setMoved(undefined);
    scrollTo(typedMatch()?.id);
  };

  onMount(() => scrollTo(highlighted()));

  function scrollTo(id: string | undefined) {
    if (!id || !list) return;
    const rows = list.querySelectorAll<HTMLElement>('[data-time-id]');
    Array.from(rows)
      .find((row) => row.dataset.timeId === id)
      ?.scrollIntoView({ block: 'nearest' });
  }

  const pick = (option: TimeOption) => {
    const minutes = parseTimeValue(option.value);
    if (minutes === undefined) return;
    const picked = pickTime(
      props.dates,
      props.field,
      optionAt(option),
      minutes
    );
    props.onChange(picked.dates, picked.changed);
    props.onClose?.();
  };

  const move = (step: number) => {
    const all = options();
    let index = all.findIndex((option) => option.id === highlighted());
    // With no row highlighted, Down starts at the first row and Up at the last.
    if (index < 0) index = step > 0 ? -1 : 0;
    const next = all[(index + step + all.length) % all.length];
    setMoved(next?.id);
    scrollTo(next?.id);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      props.onClose?.();
    } else if (
      event.key === 'ArrowDown' ||
      (event.ctrlKey && event.key === 'j')
    ) {
      event.preventDefault();
      move(1);
    } else if (
      event.key === 'ArrowUp' ||
      (event.ctrlKey && event.key === 'k')
    ) {
      event.preventDefault();
      move(-1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const typed = query().trim();
      const chosen = options().find((candidate) => candidate.id === moved());
      const option =
        chosen ??
        (typed
          ? typedTimeOption(options(), typed, props.hour12)
          : options().find((candidate) => candidate.id === highlighted()));
      if (option) pick(option);
    }
  };

  const pickDay = (day: Date) => {
    const picked = changeDay(props.dates, props.field, day);
    props.onChange(picked.dates, picked.changed);
    setShowCalendar(false);
    input.focus();
  };

  useSearchInputFocus(() => input);
  const keepSearchFocus = (event: Event) => event.preventDefault();

  return (
    <div
      class={cn(
        'relative flex min-h-0 flex-col not-touch:min-w-70',
        props.fillHeight && 'flex-1'
      )}
    >
      <div class="flex w-full shrink-0 items-center gap-2 border-b border-edge-muted px-2 py-2">
        <ClockIcon class="size-4 text-ink-muted" />
        <input
          ref={input}
          class="w-full caret-accent"
          type="text"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={!showCalendar()}
          aria-controls={showCalendar() ? undefined : listId}
          aria-activedescendant={activeOptionId()}
          value={query()}
          onInput={(event) => typeQuery(event.currentTarget.value)}
          onKeyDown={onKeyDown}
          placeholder={
            props.field === 'start'
              ? t('taskDates.setStartTime')
              : t('taskDates.setDueTime')
          }
          disabled={showCalendar()}
        />
      </div>
      <div
        class="flex min-h-0 flex-1 flex-col p-1.5"
        onPointerDown={keepSearchFocus}
        onMouseDown={keepSearchFocus}
      >
        <Show
          when={!showCalendar()}
          fallback={
            <div ref={calendar} class="min-h-0 overflow-y-auto pt-1.5">
              <StartDueCalendar
                dates={props.dates}
                field={props.field}
                onPick={pickDay}
              />
            </div>
          }
        >
          <div
            ref={list}
            id={listId}
            role="listbox"
            aria-label={
              props.field === 'start'
                ? t('taskDates.startTimes')
                : t('taskDates.dueTimes')
            }
            class={cn(
              'min-h-0 flex-1 overflow-y-auto overflow-x-hidden scrollbar-hidden',
              !props.fillHeight && 'max-h-50'
            )}
          >
            <For each={options()}>
              {(option) => (
                <div
                  id={optionId(option.id)}
                  role="option"
                  data-time-id={option.id}
                  aria-selected={option.id === currentOption()?.id}
                  class={cn(
                    'flex w-full items-center justify-between gap-1.5 rounded-lg p-1.5 px-2 text-left text-ink touch:min-h-12',
                    option.id === highlighted() && 'bg-hover'
                  )}
                  onClick={() => pick(option)}
                  onMouseEnter={() => {
                    if (!keyboardMode()) setMoved(option.id);
                  }}
                >
                  <span class="truncate">{option.label}</span>
                  <Show when={option.detail}>
                    <span class="text-xs text-ink-muted">{option.detail}</span>
                  </Show>
                </div>
              )}
            </For>
          </div>
          <div class="mt-1 border-t border-edge-muted pt-1">
            <PickerButton
              action={{
                id: 'change-day',
                label: t('taskDates.changeDay'),
                detail: weekdayAndDay(anchorDay()),
                icon: CalendarIcon,
                run: openCalendar,
              }}
            />
            {props.actions}
          </div>
        </Show>
      </div>
    </div>
  );
}
