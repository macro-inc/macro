import {
  TimeOptionItem,
  TimeOptionList,
} from '@app/components/date-time-range/DesktopCalendarTime';
import type { TimeOption } from '@app/components/date-time-range/time-options';
import { formatLocale } from '@app/lib/i18n';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import CheckIcon from '@icon/system/regular/check.svg';
import { addDays } from 'date-fns';
import { For, Show } from 'solid-js';
import { whenDateLabel } from '../../../core/when-summary';

export function WhenTimeOptions(props: {
  id: string;
  label: string;
  date: string;
  options: TimeOption[];
  selectedId: string;
  highlightedId?: string;
  onChoose: (option: TimeOption) => void;
  ref: (element: HTMLDivElement) => void;
  optionId: (option: TimeOption) => string;
}) {
  const dayLabel = (offset: number) => {
    const date = parseLocalDate(props.date.slice(0, 10));
    return date
      ? whenDateLabel(formatLocalDate(addDays(date, offset)), formatLocale())
      : '';
  };
  return (
    <TimeOptionList ref={props.ref} id={props.id} label={props.label}>
      <For each={props.options}>
        {(option, index) => (
          <>
            <Show
              when={
                option.dayOffset > 0 &&
                props.options[index() - 1]?.dayOffset !== option.dayOffset
              }
            >
              <div class="flex h-7 items-center px-2 text-xs text-ink-extra-muted">
                {dayLabel(option.dayOffset)}
              </div>
            </Show>
            <TimeOptionItem
              id={props.optionId(option)}
              selected={option.id === props.selectedId}
              highlighted={option.id === props.highlightedId}
              onChoose={() => props.onChoose(option)}
            >
              <span class="flex-1">
                {option.label.replace(/(\d)(am|pm)$/, '$1 $2')}
              </span>
              <Show when={option.detail}>
                <span class="text-ink-extra-muted">{option.detail}</span>
              </Show>
              <span class="flex w-3.5 shrink-0">
                <Show when={option.id === props.selectedId}>
                  <CheckIcon class="size-3.5 text-accent" />
                </Show>
              </span>
            </TimeOptionItem>
          </>
        )}
      </For>
    </TimeOptionList>
  );
}
