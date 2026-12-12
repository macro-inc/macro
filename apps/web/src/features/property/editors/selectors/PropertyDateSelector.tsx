import { DateSelector } from '@app/components/date-selector/date-selector';
import { t } from '@app/lib/i18n';
import { DatePickerUI } from '@core/component/DatePicker/DatePickerUI';
import { useDateSearch } from '@core/util/dateSearch/useDateSearch';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import type { DateProperty } from '@property/types';
import { useSearchInputFocus } from '@property/utils/focus';
import { createMemo, createSignal, Show } from 'solid-js';
import { formatDate } from '../../utils/formatting';
import { propertyNameInSentence } from '../../utils/system-labels';

type DateSelectorProps = {
  property: Pick<DateProperty, 'displayName'> &
    Partial<Pick<DateProperty, 'propertyDefinitionId'>>;
  selectedDate?: Date | null;
  /** Seeds the search, e.g. with the key that opened the selector. */
  initialQuery?: string;
  onSelectDate: (date: Date | null) => void;
  onClose?: () => void;
  /** Fill a sized container, such as a sheet, rather than a popover's height. */
  fillHeight?: boolean;
  /** Focus the search once the hosting menu settles; sheets leave it to a tap. */
  focusSearch?: boolean;
};

export const PropertyDateSelector = (props: DateSelectorProps) => {
  const [calendar, setCalendar] = createSignal(false);
  const [query, setQuery] = createSignal(props.initialQuery ?? '');
  const [input, setInput] = createSignal<HTMLInputElement>();
  const dates = useDateSearch({ query, showTimeInResults: false });
  const options = createMemo(() =>
    dates().map((option) => ({
      value: option.date,
      displayText: option.displayText,
      secondaryText: option.secondaryText,
    }))
  );
  useSearchInputFocus(input, () => props.focusSearch ?? true);
  return (
    <DateSelector<Date>
      options={options()}
      query={query()}
      onQueryChange={setQuery}
      currentOption={
        props.selectedDate
          ? {
              value: props.selectedDate,
              displayText: formatDate(props.selectedDate),
            }
          : undefined
      }
      isSameValue={(a, b) =>
        a.getFullYear() === b.getFullYear() &&
        a.getMonth() === b.getMonth() &&
        a.getDate() === b.getDate()
      }
      placeholder={t('taskDates.setDate', {
        name: propertyNameInSentence(props.property),
      })}
      searchIcon={<SearchIcon class="size-4 text-ink-muted" />}
      hasClear={props.selectedDate != null}
      onSelect={props.onSelectDate}
      onClear={() => props.onSelectDate(null)}
      onCustomDate={() => setCalendar(true)}
      onClose={props.onClose}
      fillHeight={props.fillHeight}
      showOptions={!calendar()}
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
