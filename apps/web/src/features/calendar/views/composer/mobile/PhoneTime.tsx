import {
  PhoneClockPill,
  PhoneClockWheels,
} from '@app/components/date-time-range/PhoneClockControls';
import {
  formatDuration,
  splitLocalDateTime,
} from '@app/components/date-time-range/time-options';
import { t } from '@app/lib/i18n';
import { differenceInMinutes, parseISO } from 'date-fns';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

type Endpoint = 'start' | 'end';

export function PhoneTimePill(props: { endpoint: Endpoint; controls: string }) {
  const model = useCalendarComposer();
  const when = model.when;
  const key = () => (props.endpoint === 'start' ? 'start-time' : 'end-time');
  return (
    <PhoneClockPill
      label={t(
        props.endpoint === 'start' ? 'calendar.startTime' : 'calendar.endTime'
      )}
      value={splitLocalDateTime(model.state()[props.endpoint]).time}
      format={model.range.timeFormat}
      controls={props.controls}
      endpoint={props.endpoint}
      expanded={when.state.active === key()}
      disabled={model.fieldIsDisabled(props.endpoint)}
      onClick={() => when.toggle(key())}
    />
  );
}

export function PhoneTimeWheels(props: { endpoint: Endpoint }) {
  const model = useCalendarComposer();
  const when = model.when;
  const duration = () => {
    if (props.endpoint !== 'end') return undefined;
    const minutes = differenceInMinutes(
      parseISO(model.state().end),
      parseISO(model.state().start)
    );
    return Number.isFinite(minutes) && minutes >= 0
      ? formatDuration(minutes)
      : undefined;
  };
  return (
    <PhoneClockWheels
      label={t(
        props.endpoint === 'start' ? 'calendar.startTime' : 'calendar.endTime'
      )}
      value={splitLocalDateTime(model.state()[props.endpoint]).time}
      format={model.range.timeFormat}
      disabled={model.fieldIsDisabled(props.endpoint)}
      duration={duration()}
      onChange={(time) => when.chooseWheelTime(props.endpoint, time)}
    />
  );
}
