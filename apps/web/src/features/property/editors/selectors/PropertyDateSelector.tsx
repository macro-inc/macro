import { DateSelector } from '@app/components/date-selector/date-selector';
import { t } from '@app/lib/i18n';
import { DatePickerUI } from '@core/component/DatePicker/DatePickerUI';
import { useDateSearch } from '@core/util/dateSearch/useDateSearch';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import type { DateProperty } from '@property/types';
import { useSearchInputFocus } from '@property/utils/focus';
import { createMemo, createSignal, Show } from 'solid-js';
import { formatDate } from '../../utils/formatting';

type DateSelectorProps = {
  property: Pick<DateProperty, 'displayName'>;
  selectedDate?: Date | null;
  /** Seeds the search, e.g. with the key that opened the selector. */
  initialQuery?: string;
  onSelectDate: (date: Date | null) => void;
  onClose?: () => void;
  /** Fill a sized container, such as a sheet, rather than a popover's height. */
  fillHeight?: boolean;
};

export const PropertyDateSelector = (props: DateSelectorProps) => {
  const [calendar, setCalendar] = createSignal(false);
  const [query, setQuery] = createSignal(props.initialQuery ?? '');
  const [input, setInput] = createSignal<HTMLInputElement>();
  const dates = useDateSearch({ query, showTimeInResults: false });
  const options = createMemo(() => {
    const all = dates();
    // Retain the existing fixed-height suggestions when a Clear row is present.
    const visible =
      props.selectedDate != null && all.length ? all.slice(0, -1) : all;
    return visible.map((option) => ({
      value: option.date,
      displayText: option.displayText,
      secondaryText: option.secondaryText,
    }));
  });
  useSearchInputFocus(input, () => true);
  return (
    <DateSelector
      options={options()}
      query={query()}
      onQueryChange={setQuery}
      currentLabel={
        props.selectedDate
          ? formatDate(props.selectedDate)
          : t('taskDates.noValue', {
              name: props.property.displayName.toLowerCase(),
            })
      }
      placeholder={t('taskDates.setDate', {
        name: props.property.displayName.toLowerCase(),
      })}
      searchIcon={<SearchIcon class="size-4 text-ink-muted" />}
      hasClear={props.selectedDate != null}
      onSelect={props.onSelectDate}
      onClear={() => props.onSelectDate(null)}
      onCustomDate={() => setCalendar(true)}
      onClose={props.onClose}
      fillHeight={props.fillHeight}
      showOptions={!calendar()}
      autoFocus={false}
      inputRef={setInput}
    >
      <Show when={calendar()}>
        <div class="min-h-0 overflow-y-auto border-b border-edge-muted text-sm flex justify-center">
          <DatePickerUI
            value={props.selectedDate || new Date()}
            onChange={(date) => {
              props.onSelectDate(date);
              props.onClose?.();
            }}
          />
        </div>
      </Show>
    </DateSelector>
  );
};
