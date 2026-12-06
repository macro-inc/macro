import { t } from '@app/lib/i18n';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import BriefcaseIcon from '@macro-inc/entity-icons/svg/briefcase.svg';
import { Button } from '@ui';
import { type JSX, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { CalendarSwatch } from '../../CalendarSwatch';
import { ComposerRow } from './ComposerRow';
import { ComposerSummary, opened } from './ComposerSummary';
import { useComposerSummaryText } from './composer-summary-text';

/**
 * The closed calendar group. A new event names its calendar over its
 * settings (only the settings until its first calendar arrives, on the same
 * button, so focus stays); a saved one, whose calendar sits by the title,
 * lists its reminders, show-as and visibility as icon-led items, defaults
 * muted.
 */
export function ComposerCalendarSummary(props: {
  disabled?: boolean;
  onOpen: () => void;
}) {
  const model = useCalendarComposer();
  const controller = model.controller;
  const { calendarDetail, calendarItems } = useComposerSummaryText();
  return (
    <Show
      when={!model.isEdit()}
      fallback={
        // The bell's column opens the group too; the button takes the keys.
        <div
          class="contents"
          onClick={() => {
            if (!props.disabled) opened('calendar', props.onOpen);
          }}
        >
          <ComposerRow icon={<BellIcon class="size-4.5" />}>
            <Button
              variant="row"
              size="select"
              class="h-9 justify-start gap-4 overflow-hidden focus-visible:outline-none"
              fullWidth
              disabled={props.disabled}
            >
              <CalendarItem
                label={calendarItems().reminders.label}
                isDefault={calendarItems().reminders.isDefault}
              />
              <CalendarItem
                icon={<BriefcaseIcon class="size-4.5" />}
                label={calendarItems().showAs.label}
                isDefault={calendarItems().showAs.isDefault}
              />
              <CalendarItem
                icon={<EyeIcon class="size-4.5" />}
                label={calendarItems().visibility.label}
                isDefault={calendarItems().visibility.isDefault}
              />
            </Button>
          </ComposerRow>
        </div>
      }
    >
      <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
        <ComposerSummary
          name="calendar"
          disabled={props.disabled}
          title={
            <Show
              when={model.showsCalendarChoice()}
              fallback={calendarDetail()}
            >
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
    </Show>
  );
}

function CalendarItem(props: {
  icon?: JSX.Element;
  label: string;
  isDefault: boolean;
}) {
  return (
    <span class="flex min-w-0 items-center gap-2">
      <Show when={props.icon}>
        <span aria-hidden="true" class="flex shrink-0 text-ink-muted">
          {props.icon}
        </span>
      </Show>
      <span class="truncate" classList={{ 'text-ink-muted': props.isDefault }}>
        {props.label}
      </span>
    </span>
  );
}
