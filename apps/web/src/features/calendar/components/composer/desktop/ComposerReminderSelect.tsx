import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Dropdown } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { createComposerReminders } from '../../../primitives/create-composer-reminders';
import { formatReminderOffset } from '../../../utils/event-reminders';
import { ComposerCustomReminder } from '../parts/ComposerCustomReminder';
import {
  ComposerCheckboxItem,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from '../parts/ComposerMenu';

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
        <ComposerMenuTrigger
          label={t('calendar.reminder')}
          row
          disabled={disabled()}
          field
        >
          {minutes().length
            ? t('calendar.reminderCount', { count: minutes().length })
            : t('calendar.noReminders')}
        </ComposerMenuTrigger>
        <ComposerMenuContent>
          <For each={reminders.offsets()}>
            {(offset) => {
              const label = () => formatReminderOffset(offset);
              const checked = () => minutes().includes(offset);
              return (
                <ComposerCheckboxItem
                  closeOnSelect={false}
                  checked={checked()}
                  disabled={
                    disabled() || (!checked() && !controller.canAddReminder())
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
                </ComposerCheckboxItem>
              );
            }}
          </For>
          <Dropdown.Separator class="my-1 border-t border-edge-divider" />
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
        </ComposerMenuContent>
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
