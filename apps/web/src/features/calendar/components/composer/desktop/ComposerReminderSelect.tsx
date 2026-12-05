import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { createComposerReminders } from '../../../primitives/create-composer-reminders';
import { formatReminderOffset } from '../../../utils/event-reminders';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { ComposerCustomReminder } from '../parts/ComposerCustomReminder';

/** Full-width reminder picker for the desktop composer. */
export function ComposerReminderSelect() {
  const model = useCalendarComposer();
  const controller = model.controller;
  const reminders = createComposerReminders({
    get minutes() {
      return controller.reminderMinutes();
    },
    get canAdd() {
      return controller.canAddReminder();
    },
    get preservedCount() {
      return controller.preservedReminderCount();
    },
    get disabled() {
      return model.fieldIsDisabled('reminders');
    },
    onChange: controller.setReminderMinutes,
  });
  const [custom, setCustom] = createSignal(false);
  const minutes = controller.reminderMinutes;
  const disabled = () => model.fieldIsDisabled('reminders');
  return (
    <div class="flex min-w-0 flex-col gap-1">
      <Dropdown
        placement="bottom-start"
        onOpenChange={(open) => {
          if (!open) setCustom(false);
        }}
      >
        <Dropdown.Trigger
          variant="value"
          finish="flat"
          size="select"
          fullWidth
          aria-label={t('calendar.reminder')}
          disabled={disabled()}
        >
          <span class="min-w-0 flex-1 truncate text-left">
            {minutes().length
              ? minutes().map(formatReminderOffset).join(', ')
              : t('calendar.addReminder')}
          </span>
          <CaretDownIcon class="size-3.5" />
        </Dropdown.Trigger>
        <MenuLayer>
          <Dropdown.Content
            onPointerDownOutside={closeMenuWithoutCreatingEvent}
            portalScope="local"
            class="min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
          >
            <Dropdown.Group>
              <For each={reminders.offsets()}>
                {(offset) => {
                  const label = () => formatReminderOffset(offset);
                  const checked = () => minutes().includes(offset);
                  return (
                    <Dropdown.CheckboxItem
                      closeOnSelect={false}
                      class={checked() ? 'bg-ink/6' : undefined}
                      indicator={
                        <span class="size-4 shrink-0">
                          <Show when={checked()}>
                            <CheckIcon class="size-4 text-ink-muted" />
                          </Show>
                        </span>
                      }
                      checked={checked()}
                      disabled={
                        disabled() ||
                        (!checked() && !controller.canAddReminder())
                      }
                      onChange={(selected) => {
                        const interaction = beginInteraction(
                          'calendar.composer.reminder.select'
                        );
                        try {
                          if (selected) reminders.add(offset);
                          else {
                            const index = minutes().indexOf(offset);
                            if (index !== -1) reminders.remove(index);
                          }
                        } finally {
                          interaction.end();
                        }
                      }}
                    >
                      <span class="min-w-0 flex-1 truncate">{label()}</span>
                    </Dropdown.CheckboxItem>
                  );
                }}
              </For>
              <Show when={!custom()}>
                <Dropdown.Item
                  disabled={disabled() || !controller.canAddReminder()}
                  closeOnSelect={false}
                  onSelect={() => setCustom(true)}
                >
                  {t('calendar.customReminder')}
                </Dropdown.Item>
              </Show>
              <Show when={custom()}>
                <ComposerCustomReminder
                  disabled={disabled() || !controller.canAddReminder()}
                  onAdd={(offset) => {
                    reminders.add(offset);
                    setCustom(false);
                  }}
                />
              </Show>
            </Dropdown.Group>
          </Dropdown.Content>
        </MenuLayer>
      </Dropdown>
      <Show when={controller.preservedReminderCount() > 0}>
        <p class="text-xs text-ink-muted">
          {t('calendar.otherNotificationsPreserved', {
            count: controller.preservedReminderCount(),
          })}
        </p>
      </Show>
    </div>
  );
}
