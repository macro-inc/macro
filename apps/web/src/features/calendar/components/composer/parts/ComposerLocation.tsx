import { t } from '@app/lib/i18n';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

export function ComposerLocation(
  props: { inputRef?: (element: HTMLInputElement) => void } = {}
) {
  const model = useCalendarComposer();
  return (
    <input
      ref={props.inputRef}
      type="text"
      class="h-8 w-full rounded-lg bg-ink/6 px-3 text-sm text-ink outline-none placeholder:text-ink-extra-muted"
      value={model.state().location}
      onInput={(event) =>
        model.controller.setField('location', event.currentTarget.value)
      }
      disabled={model.fieldIsDisabled('location')}
      aria-label={t('calendar.location')}
      placeholder={t('calendar.addLocation')}
      onKeyDown={(event) => {
        if (event.key === 'Enter' || event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          event.currentTarget.blur();
        }
      }}
    />
  );
}
