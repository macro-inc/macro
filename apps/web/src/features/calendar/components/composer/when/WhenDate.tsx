import { formatLocale, t } from '@app/lib/i18n';
import { Button, cn } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { whenDateLabel } from '../../../core/when-summary';
import {
  composerFieldButtonClasses,
  composerSelectTriggerClasses,
} from '../parts/ComposerFieldRow';

export function WhenDate(props: {
  endpoint: 'start' | 'end';
  desktop?: boolean;
}) {
  const model = useCalendarComposer();
  const when = model.when;
  const key = () => (props.endpoint === 'start' ? 'start-date' : 'end-date');
  const invalid = () => model.rangeErrorField() === key();
  return (
    <Button
      variant="value"
      size="md"
      class={(props.desktop
        ? composerSelectTriggerClasses
        : composerFieldButtonClasses)(
        cn(
          props.desktop ? 'w-20' : 'w-27.5',
          'h-9 keyboard:focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0 not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover aria-invalid:border-failure'
        )
      )}
      aria-invalid={invalid() || undefined}
      data-composer-date={props.endpoint}
      aria-label={t(
        props.endpoint === 'start'
          ? 'calendar.composerEditStartDate'
          : 'calendar.composerEditEndDate'
      )}
      aria-expanded={
        !model.fieldIsDisabled(props.endpoint) && when.state.active === key()
      }
      aria-haspopup="grid"
      disabled={model.fieldIsDisabled(props.endpoint)}
      onClick={() => when.toggle(key())}
    >
      {whenDateLabel(
        model.state()[props.endpoint],
        formatLocale(),
        props.desktop
      )}
    </Button>
  );
}
