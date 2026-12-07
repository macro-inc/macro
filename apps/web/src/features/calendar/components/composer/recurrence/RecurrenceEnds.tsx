import { t } from '@app/lib/i18n';
import { DatePicker, RadioGroup } from '@ui';
import { useCustomRecurrence } from '../../../context/custom-recurrence-context';
import { RecurrenceNumber } from './RecurrenceFrequency';

export const RECURRENCE_END_LABELS = {
  never: 'calendar.recurrenceNever',
  on: 'calendar.recurrenceOn',
  after: 'calendar.recurrenceAfter',
} as const;

/** Never, on a date, or after a count: the choices in one column, their fields in the next. */
export function RecurrenceEnds() {
  const model = useCustomRecurrence();
  const ends = () => model.input.value.ends;
  return (
    <RadioGroup
      value={ends().kind}
      onChange={model.ends}
      disabled={model.input.disabled}
      aria-label={t('calendar.recurrenceEnds')}
      class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-2"
    >
      <RadioGroup.Item value="never" class="col-span-2 h-9 gap-2">
        <RadioGroup.ItemControl />
        <RadioGroup.ItemLabel>
          {t(RECURRENCE_END_LABELS.never)}
        </RadioGroup.ItemLabel>
      </RadioGroup.Item>
      <RadioGroup.Item value="on" class="gap-2">
        <RadioGroup.ItemControl />
        <RadioGroup.ItemLabel>
          {t(RECURRENCE_END_LABELS.on)}
        </RadioGroup.ItemLabel>
      </RadioGroup.Item>
      <DatePicker
        value={model.endDate()}
        onChange={model.onDate}
        disabled={model.input.disabled}
        aria-label={t('calendar.recurrenceEndDate')}
        aria-invalid={
          (ends().kind === 'on' && model.endDate() === '') || undefined
        }
        variant="value"
        size="field"
        class="w-44 rounded-lg text-sm keyboard:focus-visible:ring-0 keyboard:focus-visible:overlay-button-tertiary-hover not-touch:enabled:hover:overlay-button-tertiary-hover"
      />
      <RadioGroup.Item value="after" class="gap-2">
        <RadioGroup.ItemControl />
        <RadioGroup.ItemLabel>
          {t(RECURRENCE_END_LABELS.after)}
        </RadioGroup.ItemLabel>
      </RadioGroup.Item>
      <div class="flex items-center gap-2">
        <RecurrenceNumber
          value={model.count()}
          invalid={
            ends().kind === 'after' &&
            (!Number.isInteger(model.count()) || model.count() < 1)
          }
          disabled={model.input.disabled}
          label={t('calendar.recurrenceEndCount')}
          onChange={model.afterCount}
        />
        <span class="text-sm text-ink-muted">
          {t('calendar.recurrenceOccurrences', { count: model.count() })}
        </span>
      </div>
    </RadioGroup>
  );
}
