import { t } from '@app/lib/i18n';
import { Dropdown, Input } from '@ui';
import { For } from 'solid-js';
import { useCustomRecurrence } from '../../../context/custom-recurrence-context';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from '../parts/ComposerMenu';

export const RECURRENCE_FREQUENCIES = [
  { value: 'DAILY', label: 'calendar.recurrenceDay' },
  { value: 'WEEKLY', label: 'calendar.recurrenceWeek' },
  { value: 'MONTHLY', label: 'calendar.recurrenceMonth' },
  { value: 'YEARLY', label: 'calendar.recurrenceYear' },
] as const;

export function RecurrenceFrequency() {
  const model = useCustomRecurrence();
  const label = () => {
    const frequency = RECURRENCE_FREQUENCIES.find(
      (item) => item.value === model.input.value.frequency
    );
    return t(frequency?.label ?? 'calendar.recurrenceDay', {
      count: model.input.value.interval,
    });
  };
  const invalid = () =>
    !Number.isInteger(model.input.value.interval) ||
    model.input.value.interval < 1;
  return (
    <div class="flex flex-wrap items-center gap-2">
      <span class="text-sm text-ink-muted">{t('calendar.repeatEvery')}</span>
      <RecurrenceNumber
        value={model.input.value.interval}
        invalid={invalid()}
        disabled={model.input.disabled}
        label={t('calendar.repeatInterval')}
        onChange={model.interval}
      />
      <Dropdown placement="bottom-start">
        <ComposerMenuTrigger
          label={t('calendar.repeatUnit')}
          disabled={model.input.disabled}
        >
          {label()}
        </ComposerMenuTrigger>
        <ComposerMenuContent>
          <Dropdown.RadioGroup
            value={model.input.value.frequency}
            onChange={model.frequency}
          >
            <For each={RECURRENCE_FREQUENCIES}>
              {(frequency) => (
                <Dropdown.RadioItem value={frequency.value} closeOnSelect>
                  <span class="flex-1">
                    {t(frequency.label, {
                      count: model.input.value.interval,
                    })}
                  </span>
                  <ComposerMenuCheck />
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
        </ComposerMenuContent>
      </Dropdown>
    </div>
  );
}

/** A whole-number field drawn like the composer's other value fields. */
export function RecurrenceNumber(props: {
  value: number;
  invalid: boolean;
  disabled?: boolean;
  label: string;
  onChange: (value: number) => void;
}) {
  return (
    <Input
      type="number"
      min="1"
      variant="value"
      size="field"
      class="w-16 rounded-lg text-sm keyboard:focus-visible:ring-0 not-touch:enabled:hover:overlay-button-tertiary-hover"
      value={Number.isFinite(props.value) ? props.value : ''}
      aria-label={props.label}
      aria-invalid={props.invalid || undefined}
      disabled={props.disabled}
      onInput={(event) => props.onChange(event.currentTarget.valueAsNumber)}
    />
  );
}
