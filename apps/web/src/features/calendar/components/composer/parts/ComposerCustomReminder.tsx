import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Button, Dropdown, Input } from '@ui';
import { createSignal, For } from 'solid-js';
import { customReminderMinutes } from '../../../utils/event-reminders';
import { composerSelectTriggerClasses } from './ComposerFieldRow';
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
  // The typed digits, never a number: an empty or invalid amount stays empty.
  const [amount, setAmount] = createSignal('');
  // The failure edge shows once the amount was edited or Enter was pressed.
  const [touched, setTouched] = createSignal(false);
  const [unit, setUnit] = createSignal<ReminderUnit>('minutes');
  const units = () => [
    { value: 'minutes' as const, label: t('calendar.reminderUnitMinutes') },
    { value: 'hours' as const, label: t('calendar.reminderUnitHours') },
    { value: 'days' as const, label: t('calendar.reminderUnitDays') },
  ];
  const minutes = () => customReminderMinutes(amount(), unit());
  const invalid = () => touched() && minutes() === undefined;
  const add = () => {
    setTouched(true);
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
      <Input
        ref={(element: HTMLInputElement) =>
          queueMicrotask(() => {
            if (element.isConnected) element.focus();
          })
        }
        variant="value"
        size="field"
        type="text"
        inputMode="numeric"
        class="w-20 rounded-lg text-sm keyboard:focus-visible:ring-0 not-touch:enabled:hover:overlay-button-tertiary-hover"
        aria-label={t('calendar.customReminderAmount')}
        aria-invalid={invalid() || undefined}
        disabled={props.disabled}
        value={amount()}
        onInput={(event) => {
          const digits = event.currentTarget.value.replace(/\D/g, '');
          event.currentTarget.value = digits;
          setAmount(digits);
          setTouched(true);
        }}
        // The menu around this row reads typed keys as typeahead; Enter adds.
        onKeyDown={(event) => {
          if (event.key !== 'Escape') event.stopPropagation();
          if (event.key === 'Enter') {
            event.preventDefault();
            add();
          }
        }}
      />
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
        class={composerSelectTriggerClasses('ml-auto h-9')}
        disabled={props.disabled || minutes() === undefined}
        onClick={add}
      >
        {t('common.add')}
      </Button>
    </div>
  );
}
