import { DesktopCalendarTime } from '@app/components/date-time-range/DesktopCalendarTime';
import {
  dayOffsetBetween,
  selectedTimeOptionId,
  splitLocalDateTime,
} from '@app/components/date-time-range/time-options';
import { t } from '@app/lib/i18n';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { WhenTimeOptions } from './WhenTimeOptions';

export function WhenTime(props: {
  endpoint: 'start' | 'end';
  compact?: boolean;
  /** A phone sheet's field: 36px and rounded, as the date beside it. */
  phone?: boolean;
}) {
  const composer = useCalendarComposer();
  const when = composer.when;
  const key = () => (props.endpoint === 'start' ? 'start-time' : 'end-time');
  const value = () => splitLocalDateTime(composer.state()[props.endpoint]).time;
  return (
    <DesktopCalendarTime
      label={t(
        props.endpoint === 'start' ? 'calendar.startTime' : 'calendar.endTime'
      )}
      value={value()}
      format={composer.range.timeFormat}
      options={when.timeOptions(props.endpoint)}
      selectedId={selectedTimeOptionId(
        value(),
        props.endpoint === 'end'
          ? dayOffsetBetween(composer.state().start, composer.state().end)
          : 0
      )}
      disabled={composer.fieldIsDisabled(props.endpoint)}
      open={when.state.active === key()}
      compact={props.compact}
      invalid={composer.rangeErrorField() === `${props.endpoint}-time`}
      class={
        props.phone
          ? 'h-9 w-27.5 flex-none rounded-full text-base keyboard:has-focus-visible:inset-ring-0'
          : // 36px like the selects beside it (44px to touch), with no focus ring.
            'h-9 touch:h-11 keyboard:has-focus-visible:inset-ring-0 not-touch:has-enabled:hover:overlay-button-tertiary-hover'
      }
      onPointerDownOutside={closeMenuWithoutCreatingEvent}
      onOpen={(reset) => when.open(key(), reset)}
      onClose={() => when.open('when')}
      onChange={(option) => when.chooseTime(props.endpoint, option)}
      renderOptions={(options) => (
        <WhenTimeOptions {...options} date={composer.state().start} />
      )}
    />
  );
}
