import { t } from '@app/lib/i18n';
import { Select } from '@ui';
import { createMemo, createSignal } from 'solid-js';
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
      <Select.Trigger aria-label={props.label}>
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
 * A card's expiry as a month and a year. A half-picked expiry stays here
 * until both are chosen; `—` in either clears it.
 */
export function CardExpiryField(props: {
  value: PasswordCardExpiry | null;
  onChange: (value: PasswordCardExpiry | null) => void;
}) {
  const [month, setMonth] = createSignal(props.value?.month ?? null);
  const [year, setYear] = createSignal(props.value?.year ?? null);
  // Kobalte re-asserts its selection with onChange; an unchanged pick
  // writes nothing, or the answer would edit the draft that produced it.
  const pick = (picked: { month: number | null; year: number | null }) => {
    if (picked.month === month() && picked.year === year()) return;
    setMonth(picked.month);
    setYear(picked.year);
    if (picked.month === null || picked.year === null) {
      if (props.value) props.onChange(null);
      return;
    }
    props.onChange({ year: picked.year, month: picked.month });
  };
  const storedYear = createMemo(() => props.value?.year);
  const yearOptions = createMemo(() => [
    NONE,
    ...cardExpiryYears(new Date().getFullYear(), storedYear()).map((value) => ({
      value,
      label: String(value),
    })),
  ]);
  return (
    <div class="flex items-center gap-2">
      <ExpirySelect
        label={t('passwords.cardExpiryMonth')}
        options={MONTH_OPTIONS}
        value={month()}
        onChange={(value) => pick({ month: value, year: year() })}
      />
      <ExpirySelect
        label={t('passwords.cardExpiryYear')}
        options={yearOptions()}
        value={year()}
        onChange={(value) => pick({ month: month(), year: value })}
      />
    </div>
  );
}
