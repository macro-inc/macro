import { t } from '@app/lib/i18n';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { CalendarSwatch } from '../../CalendarSwatch';
import { ComposerRow } from './ComposerRow';
import { ComposerSummary } from './ComposerSummary';
import { useComposerSummaryText } from './composer-summary-text';

/**
 * A new event's closed calendar group: its calendar over its settings (only
 * the settings until its first calendar arrives, on the same button, so
 * focus stays).
 */
export function ComposerCalendarSummary(props: {
  disabled?: boolean;
  onOpen: () => void;
}) {
  const model = useCalendarComposer();
  const controller = model.controller;
  const { calendarDetail } = useComposerSummaryText();
  return (
    <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
      <ComposerSummary
        name="calendar"
        disabled={props.disabled}
        title={
          <Show when={model.showsCalendarChoice()} fallback={calendarDetail()}>
            <span class="flex min-h-6 items-center gap-2">
              <CalendarSwatch
                color={
                  controller.selectedCalendarOption()?.color ??
                  DEFAULT_CALENDAR_SOURCE.color
                }
                class="rounded-sm"
              />
              {controller.selectedCalendarOption()?.label ??
                t('calendar.chooseCalendar')}
            </span>
          </Show>
        }
        detail={model.showsCalendarChoice() ? calendarDetail() : undefined}
        onOpen={props.onOpen}
      />
    </ComposerRow>
  );
}
