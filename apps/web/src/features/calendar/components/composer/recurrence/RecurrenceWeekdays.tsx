import { formatLocale, t } from '@app/lib/i18n';
import { Button } from '@ui';
import { For } from 'solid-js';
import { useCustomRecurrence } from '../../../context/custom-recurrence-context';
import { weekdayChoices } from '../../../utils/recurrence';

export function RecurrenceWeekdays() {
  const model = useCustomRecurrence();
  return (
    <div class="flex flex-col gap-1.5">
      <span class="text-sm text-ink-muted">{t('calendar.repeatOn')}</span>
      <div class="flex flex-wrap gap-1">
        <For each={weekdayChoices(formatLocale())}>
          {(day) => (
            <Button
              type="button"
              variant={
                model.input.value.byDay.includes(day.code)
                  ? 'accent'
                  : 'secondary'
              }
              size="icon-sm"
              aria-label={day.label}
              aria-pressed={model.input.value.byDay.includes(day.code)}
              disabled={model.input.disabled}
              onClick={() => model.toggleDay(day.code)}
            >
              {day.shortLabel}
            </Button>
          )}
        </For>
      </div>
    </div>
  );
}
