import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

/**
 * The kind select an existing event shows. Providers can't change a saved
 * event's kind, so it stays disabled; creation choices live under the title.
 */
export function ComposerHeaderKind() {
  const model = useCalendarComposer();
  return (
    <Button
      variant="value"
      finish="flat"
      size="md"
      class="h-9"
      aria-label={t('calendar.eventKind')}
      disabled
    >
      {model.controller.eventKind() === 'out_of_office'
        ? t('calendar.eventKindOutOfOffice')
        : t('calendar.eventKindEvent')}
      <CaretDownIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
    </Button>
  );
}
