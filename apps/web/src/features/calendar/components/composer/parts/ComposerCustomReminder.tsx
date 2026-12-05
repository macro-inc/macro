import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Button, Dropdown, Input, MenuLayer } from '@ui';
import { createSignal, For } from 'solid-js';
import { customReminderMinutes } from '../../../utils/event-reminders';

/** The same inline custom offset editor in desktop and phone reminder menus. */
export function ComposerCustomReminder(props: {
  disabled: boolean;
  onAdd: (minutes: number) => void;
}) {
  const [amount, setAmount] = createSignal('');
  const [unit, setUnit] = createSignal<'minutes' | 'hours' | 'days'>('minutes');
  const units = () => [
    { value: 'minutes' as const, label: t('calendar.reminderUnitMinutes') },
    { value: 'hours' as const, label: t('calendar.reminderUnitHours') },
    { value: 'days' as const, label: t('calendar.reminderUnitDays') },
  ];
  const add = () => {
    const minutes = customReminderMinutes(amount(), unit());
    if (props.disabled || minutes === undefined) return;
    const interaction = beginInteraction('calendar.composer.reminder.custom');
    try {
      props.onAdd(minutes);
    } finally {
      interaction.end();
    }
  };
  return (
    <div class="flex items-center gap-2 p-1">
      <Input
        ref={(element) =>
          queueMicrotask(() => {
            if (element.isConnected) element.focus();
          })
        }
        type="number"
        inputmode="numeric"
        min="0"
        step="1"
        variant="value"
        size="md"
        class="min-w-0 flex-1"
        aria-label={t('calendar.customReminderAmount')}
        aria-invalid={
          amount() !== '' &&
          customReminderMinutes(amount(), unit()) === undefined
        }
        disabled={props.disabled}
        value={amount()}
        onInput={(event) => setAmount(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') event.stopPropagation();
          if (event.key === 'Enter') {
            event.preventDefault();
            add();
          }
        }}
      />
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          as={Button}
          variant="value"
          size="md"
          disabled={props.disabled}
        >
          {units().find((option) => option.value === unit())?.label}
        </Dropdown.Trigger>
        <MenuLayer>
          <Dropdown.Content
            portalScope="local"
            class="min-w-[var(--kb-popper-anchor-width)] w-max"
          >
            <Dropdown.RadioGroup value={unit()}>
              <For each={units()}>
                {(option) => (
                  <Dropdown.RadioItem
                    value={option.value}
                    class={unit() === option.value ? 'bg-ink/6' : undefined}
                    onSelect={() => setUnit(option.value)}
                  >
                    {option.label}
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.Content>
        </MenuLayer>
      </Dropdown>
    </div>
  );
}
