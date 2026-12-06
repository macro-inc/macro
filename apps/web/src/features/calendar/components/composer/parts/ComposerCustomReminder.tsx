import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Button, Dropdown, NumberUnitInput } from '@ui';
import { createSignal, For } from 'solid-js';
import { customReminderMinutes } from '../../../utils/event-reminders';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from './ComposerMenu';

type ReminderUnit = 'minutes' | 'hours' | 'days';

/** The same inline custom offset editor in desktop and phone reminder menus. */
export function ComposerCustomReminder(props: {
  disabled: boolean;
  onAdd: (minutes: number) => void;
}) {
  // NaN while empty: the number field's own empty value.
  const [amount, setAmount] = createSignal(Number.NaN);
  const [unit, setUnit] = createSignal<ReminderUnit>('minutes');
  const units = () => [
    { value: 'minutes' as const, label: t('calendar.reminderUnitMinutes') },
    { value: 'hours' as const, label: t('calendar.reminderUnitHours') },
    { value: 'days' as const, label: t('calendar.reminderUnitDays') },
  ];
  const minutes = () =>
    Number.isNaN(amount())
      ? undefined
      : customReminderMinutes(String(amount()), unit());
  const add = () => {
    const value = minutes();
    if (props.disabled || value === undefined) return;
    const interaction = beginInteraction('calendar.composer.reminder.custom');
    try {
      props.onAdd(value);
    } finally {
      interaction.end();
    }
  };
  return (
    <div class="flex items-center gap-2 p-1">
      <NumberUnitInput
        minValue={0}
        step={1}
        formatOptions={{ maximumFractionDigits: 0, useGrouping: false }}
        disabled={props.disabled}
        rawValue={amount()}
        validationState={
          !Number.isNaN(amount()) && minutes() === undefined
            ? 'invalid'
            : 'valid'
        }
        onRawValueChange={setAmount}
        // The menu around this row reads typed keys as typeahead; Enter adds.
        onKeyDown={(event: KeyboardEvent) => {
          if (event.key !== 'Escape') event.stopPropagation();
          if (event.key === 'Enter') {
            event.preventDefault();
            add();
          }
        }}
      >
        <NumberUnitInput.Frame>
          <NumberUnitInput.Input
            ref={(element: HTMLInputElement) =>
              queueMicrotask(() => {
                if (element.isConnected) element.focus();
              })
            }
            aria-label={t('calendar.customReminderAmount')}
          />
        </NumberUnitInput.Frame>
      </NumberUnitInput>
      <Dropdown placement="bottom-start">
        <ComposerMenuTrigger
          label={t('calendar.customReminderUnit')}
          disabled={props.disabled}
        >
          {units().find((option) => option.value === unit())?.label}
        </ComposerMenuTrigger>
        <ComposerMenuContent>
          <Dropdown.RadioGroup value={unit()}>
            <For each={units()}>
              {(option) => (
                <Dropdown.RadioItem
                  value={option.value}
                  onSelect={() => setUnit(option.value)}
                >
                  {option.label}
                  <ComposerMenuCheck />
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
        </ComposerMenuContent>
      </Dropdown>
      <Button
        variant="secondary"
        size="md"
        class="ml-auto"
        disabled={props.disabled || minutes() === undefined}
        onClick={add}
      >
        {t('common.add')}
      </Button>
    </div>
  );
}
