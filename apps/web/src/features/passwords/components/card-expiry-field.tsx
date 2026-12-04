import { t } from '@app/lib/i18n';
import { Select } from '@ui';
import { createMemo } from 'solid-js';
import { cardExpiryYears } from '../core/kinds';
import type { PasswordCardExpiry } from '../core/types';

type ExpiryOption = { value: number | null; label: string };

const NONE: ExpiryOption = { value: null, label: '—' };
const MONTH_OPTIONS: ExpiryOption[] = [
  NONE,
  ...Array.from({ length: 12 }, (_, index) => ({
    value: index + 1,
    label: String(index + 1).padStart(2, '0'),
  })),
];

function ExpirySelect(props: {
  id?: string;
  label: string;
  options: ExpiryOption[];
  value: number | null;
  onChange: (value: number | null) => void;
}) {
  return (
    <Select<ExpiryOption>
      class="min-w-0 flex-1"
      options={props.options}
      optionValue={(option) => String(option.value)}
      optionTextValue="label"
      value={
        props.options.find((option) => option.value === props.value) ?? NONE
      }
      onChange={(option) => option && props.onChange(option.value)}
      disallowEmptySelection
    >
      <Select.Trigger id={props.id} aria-label={props.label}>
        <Select.Value<ExpiryOption>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content portalScope="local">
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}

/**
 * A card's expiry as a month and a year. The first pick fills the other half
 * with this month or year, so what shows is always what saves; `—` in either
 * clears both.
 */
export function CardExpiryField(props: {
  id: string;
  value: PasswordCardExpiry | null;
  onChange: (value: PasswordCardExpiry | null) => void;
}) {
  // Kobalte re-asserts its selection with onChange; an unchanged pick
  // writes nothing, or the answer would edit the draft that produced it.
  const pick = (month: number | null, year: number | null) => {
    if (
      month === (props.value?.month ?? null) &&
      year === (props.value?.year ?? null)
    )
      return;
    if (month === null || year === null) {
      if (props.value) props.onChange(null);
      return;
    }
    props.onChange({ year, month });
  };
  const today = () => new Date();
  const storedYear = createMemo(() => props.value?.year);
  const yearOptions = createMemo(() => [
    NONE,
    ...cardExpiryYears(today().getFullYear(), storedYear()).map((value) => ({
      value,
      label: String(value),
    })),
  ]);
  return (
    <div class="flex items-center gap-2">
      <ExpirySelect
        id={props.id}
        label={t('passwords.cardExpiryMonth')}
        options={MONTH_OPTIONS}
        value={props.value?.month ?? null}
        onChange={(month) =>
          pick(
            month,
            month === null ? null : (props.value?.year ?? today().getFullYear())
          )
        }
      />
      <ExpirySelect
        label={t('passwords.cardExpiryYear')}
        options={yearOptions()}
        value={props.value?.year ?? null}
        onChange={(year) =>
          pick(
            year === null
              ? null
              : (props.value?.month ?? today().getMonth() + 1),
            year
          )
        }
      />
    </div>
  );
}
