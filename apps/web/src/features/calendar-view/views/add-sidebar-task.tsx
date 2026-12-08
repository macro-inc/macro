import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Popover } from '@kobalte/core/popover';
import { Button, MenuLayer } from '@ui';
import { createSignal, Show } from 'solid-js';
import { CalendarSidebarTaskPicker } from './shared/sidebar-task-picker';

export function AddSidebarTask(props: { onAdded: () => void }) {
  const [open, setOpen] = createSignal(false);
  const changeOpen = (value: boolean) => {
    const interaction = beginInteraction('calendar.tasks.picker');
    try {
      setOpen(value);
    } finally {
      interaction.end();
    }
  };
  return (
    <Popover open={open()} onOpenChange={changeOpen} placement="bottom-end">
      <Popover.Trigger
        as={Button}
        variant="ghost"
        size="icon-xs"
        aria-label={t('calendar.addSidebarTask')}
      >
        <PlusIcon class="size-4" />
      </Popover.Trigger>
      <Popover.Portal>
        <MenuLayer>
          <Popover.Content
            class="menu-surface z-action-menu w-80 max-w-[calc(100vw-2rem)]"
            onPointerDownOutside={closeMenuWithoutCreatingEvent}
          >
            <Popover.Title class="sr-only">
              {t('calendar.addSidebarTask')}
            </Popover.Title>
            <Show when={open()}>
              <CalendarSidebarTaskPicker
                onClose={() => changeOpen(false)}
                onAdded={props.onAdded}
              />
            </Show>
          </Popover.Content>
        </MenuLayer>
      </Popover.Portal>
    </Popover>
  );
}
