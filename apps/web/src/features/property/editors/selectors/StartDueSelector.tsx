import { formatLocale, t } from '@app/lib/i18n';
import { parseTime } from '@core/util/dateSearch/parseTime';
import {
  type DateOption,
  useDateSearch,
} from '@core/util/dateSearch/useDateSearch';
import { useKeyPressed } from '@core/util/useKeyPressed';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import XIcon from '@icon/system/regular/x.svg';
import { cn } from '@ui';
import { differenceInCalendarDays, format } from 'date-fns';
import { createMemo, createSignal, createUniqueId, For, Show } from 'solid-js';
import { useSearchInputFocus } from '../../utils/focus';
import {
  addTime,
  clearDate,
  clockIs12Hour,
  type DateField,
  hasTimeAt,
  type PickedDates,
  pickDay,
  pickMoment,
  removeTime,
  type StartDue,
} from '../../utils/start-due';
import { StartDueTimes } from './StartDueTimes';
import {
  focusCalendarDay,
  type PickerAction,
  PickerButton,
  PickerOption,
  StartDueCalendar,
  weekdayAndDay,
} from './start-due-parts';

type StartDueSelectorProps = {
  dates: StartDue;
  /** The date this picker sets; the other one follows the rules between them. */
  field: DateField;
  /** Saves the ends in `changed`; `dates` holds both ends after the change. */
  onChange: (dates: StartDue, changed: DateField[]) => void;
  onClose?: () => void;
  fillHeight?: boolean;
  /** Focus the search once the hosting menu settles; sheets leave it to a tap. */
  focusSearch?: boolean;
};

const keepSearchFocus = (event: Event) => event.preventDefault();

/**
 * The picker a Start Date or Due Date pill or row opens: the date menu (the
 * suggestions, Pick a date…, Add time, Clear date), or once the date has a
 * time, its times. A pick saves this date, and the other one when a rule
 * between them moves it.
 */
export function StartDueSelector(props: StartDueSelectorProps) {
  const apply = (picked: PickedDates) =>
    props.onChange(picked.dates, picked.changed);
  const isSet = () => props.dates[props.field] != null;
  const clearAndClose: PickerAction = {
    id: 'clear',
    label: t('taskDates.clearDate'),
    icon: XIcon,
    run: () => {
      apply(clearDate(props.dates, props.field));
      props.onClose?.();
    },
  };

  return (
    <Show
      when={hasTimeAt(props.dates, props.field)}
      fallback={
        <DateMenu
          field={props.field}
          dates={props.dates}
          placeholder={
            props.field === 'start'
              ? t('taskDates.setStartDate')
              : t('taskDates.setDueDate')
          }
          onPick={(date, withTime) => {
            apply(
              withTime
                ? pickMoment(props.dates, props.field, date)
                : pickDay(props.dates, props.field, date)
            );
            props.onClose?.();
          }}
          actions={[
            {
              id: 'add-time',
              label: t('taskDates.addTime'),
              icon: ClockIcon,
              run: () => apply(addTime(props.dates, props.field)),
            },
            ...(isSet() ? [clearAndClose] : []),
          ]}
          onClear={() => {
            if (isSet()) apply(clearDate(props.dates, props.field));
          }}
          onClose={props.onClose}
          fillHeight={props.fillHeight}
          focusSearch={props.focusSearch}
        />
      }
    >
      <StartDueTimes
        dates={props.dates}
        field={props.field}
        hour12={clockIs12Hour()}
        onChange={props.onChange}
        onClose={props.onClose}
        fillHeight={props.fillHeight}
        actions={
          <>
            <PickerButton
              action={{
                id: 'remove-time',
                label: t('taskDates.removeTime'),
                icon: ClockIcon,
                run: () => apply(removeTime(props.dates, props.field)),
              }}
            />
            <PickerButton action={clearAndClose} />
          </>
        }
      />
    </Show>
  );
}

/**
 * A suggestion's right-hand text: the day it lands on, only where the label
 * does not already say it. Today, Tomorrow and Yesterday name their day; a
 * label with the date keeps the weekday, and one with the weekday the date.
 */
function suggestionDetail(label: string, date: Date, now = new Date()) {
  const days = differenceInCalendarDays(date, now);
  if (days >= -1 && days <= 1) return undefined;
  const text = label.toLowerCase();
  if (text.includes(format(date, 'MMM d').toLowerCase())) {
    return new Intl.DateTimeFormat(formatLocale(), { weekday: 'short' }).format(
      date
    );
  }
  if (text.includes(format(date, 'EEEE').toLowerCase())) {
    return new Intl.DateTimeFormat(formatLocale(), {
      month: 'short',
      day: 'numeric',
      ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
    }).format(date);
  }
  return weekdayAndDay(date, now);
}

/** The date suggestions for `query`, one per day: "fri" and Friday are one pick. */
function useSuggestions(query: () => string) {
  const options = useDateSearch({ query, showTimeInResults: false });
  return createMemo(() => {
    const byDay = new Map<string, DateOption>();
    for (const option of options()) {
      const day = format(option.date, 'yyyy-MM-dd');
      const kept = byDay.get(day);
      if (!kept || (kept.type !== 'preset' && option.type === 'preset')) {
        byDay.set(day, option);
      }
    }
    return [...byDay.values()];
  });
}

/**
 * The search, then the suggestions and the actions as one list the arrows
 * walk, as in the app's other command menus; Pick a date… puts the calendar
 * in its place (opened from the keyboard, with focus on its day; the arrows
 * move there from the search too), and typing brings the list back. Backspace in an empty search clears the date. A typed time (`fri
 * 3pm`) picks the date with that time.
 */
function DateMenu(props: {
  field: DateField;
  dates: StartDue;
  placeholder: string;
  onPick: (date: Date, withTime: boolean) => void;
  actions: PickerAction[];
  onClear: () => void;
  onClose?: () => void;
  fillHeight?: boolean;
  focusSearch?: boolean;
}) {
  const [query, setQuery] = createSignal('');
  const [selected, setSelected] = createSignal(0);
  const [showCalendar, setShowCalendar] = createSignal(false);
  const keyboardMode = useKeyPressed(100);
  const listId = createUniqueId();
  const rowId = (index: number) => `${listId}-${index}`;
  let input!: HTMLInputElement;
  let list: HTMLDivElement | undefined;
  let calendar: HTMLDivElement | undefined;

  const openCalendar = () => {
    setShowCalendar(true);
    if (keyboardMode()) focusCalendarDay(calendar);
  };

  const suggestions = useSuggestions(query);
  const typedTime = () => parseTime(query()) !== null;
  const suggestionRows = createMemo(() =>
    suggestions().map(
      (option): PickerAction => ({
        id: option.id,
        label: option.displayText,
        detail: suggestionDetail(option.displayText, option.date),
        run: () => props.onPick(option.date, typedTime()),
      })
    )
  );
  const actionRows = (): PickerAction[] => [
    {
      id: 'calendar',
      label: t('taskDates.pickDate'),
      icon: CalendarIcon,
      run: openCalendar,
    },
    ...props.actions,
  ];
  const rows = () => [...suggestionRows(), ...actionRows()];
  const highlighted = () => Math.min(selected(), rows().length - 1);

  const move = (step: number) => {
    const count = rows().length;
    const next = (highlighted() + step + count) % count;
    setSelected(next);
    list
      ?.querySelector(`[data-row-index="${next}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      props.onClose?.();
    } else if (
      showCalendar() &&
      (event.key === 'ArrowDown' || event.key === 'ArrowUp')
    ) {
      event.preventDefault();
      focusCalendarDay(calendar);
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
      if (!showCalendar()) rows()[highlighted()]?.run();
    } else if (
      (event.key === 'Backspace' || event.key === 'Delete') &&
      !query()
    ) {
      event.preventDefault();
      props.onClear();
    }
  };

  useSearchInputFocus(
    () => input,
    () => props.focusSearch ?? true
  );

  return (
    <div
      class={cn(
        'relative flex min-h-0 flex-col not-touch:min-w-70',
        props.fillHeight && 'flex-1'
      )}
    >
      <div class="flex w-full shrink-0 items-center gap-2 border-b border-edge-muted px-2 py-2">
        <SearchIcon class="size-4 text-ink-muted" />
        <input
          ref={input}
          class="w-full caret-accent"
          type="text"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={!showCalendar()}
          aria-controls={showCalendar() ? undefined : listId}
          aria-activedescendant={
            showCalendar() ? undefined : rowId(highlighted())
          }
          value={query()}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setSelected(0);
            setShowCalendar(false);
          }}
          onKeyDown={onKeyDown}
          placeholder={props.placeholder}
        />
      </div>
      {/* Picking a row keeps focus in the search, so the phone keyboard stays
          up. iOS devices still send mousedown after a cancelled pointerdown. */}
      <div
        class="flex min-h-0 flex-1 flex-col"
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
                onPick={(day) => props.onPick(day, false)}
              />
            </div>
          }
        >
          <Show when={query().trim() && suggestionRows().length === 0}>
            <div class="px-1.5 pt-3 pb-1 text-center text-sm text-ink-muted">
              {t('taskDates.noDatesMatch', { query: query() })}
            </div>
          </Show>
          <div
            ref={list}
            id={listId}
            role="listbox"
            aria-label={
              props.field === 'start'
                ? t('taskDates.startDates')
                : t('taskDates.dueDates')
            }
            class={cn(
              'min-h-0 flex-1 overflow-y-auto overflow-x-hidden scrollbar-hidden p-1.5',
              !props.fillHeight && 'max-h-96'
            )}
          >
            <For each={suggestionRows()}>
              {(row, index) => (
                <PickerOption
                  id={rowId(index())}
                  action={row}
                  index={index()}
                  highlighted={index() === highlighted()}
                  onHover={() => {
                    if (!keyboardMode()) setSelected(index());
                  }}
                />
              )}
            </For>
            <div
              class={cn(
                suggestionRows().length > 0 &&
                  'mt-1 border-t border-edge-muted pt-1'
              )}
            >
              <For each={actionRows()}>
                {(row, index) => {
                  const at = () => suggestionRows().length + index();
                  return (
                    <PickerOption
                      id={rowId(at())}
                      action={row}
                      index={at()}
                      highlighted={at() === highlighted()}
                      onHover={() => {
                        if (!keyboardMode()) setSelected(at());
                      }}
                    />
                  );
                }}
              </For>
            </div>
          </div>
        </Show>
      </div>
    </div>
  );
}
