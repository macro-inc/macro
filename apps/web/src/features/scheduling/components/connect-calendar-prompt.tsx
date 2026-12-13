import { t } from '@app/lib/i18n';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import { Button } from '@ui';

/** A personal booking page starts only once a calendar is connected. */
export function ConnectCalendarPrompt(props: {
  error?: string;
  onConnect: () => void;
}) {
  return (
    <div class="flex flex-col items-center gap-3 px-6 py-8 text-center">
      <CalendarIcon class="size-7 text-ink-muted" />
      <h2 class="font-semibold">{t('calendar.connectYourCalendar')}</h2>
      <p
        role={props.error ? 'alert' : undefined}
        class="max-w-sm text-sm text-ink-muted"
      >
        {props.error ?? t('calendar.connectForBookingLink')}
      </p>
      <Button variant="primary" size="md" onClick={props.onConnect}>
        {t('calendar.connectCalendar')}
      </Button>
    </div>
  );
}
