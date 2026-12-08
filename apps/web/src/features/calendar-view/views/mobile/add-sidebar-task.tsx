import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button } from '@ui';
import { createSignal } from 'solid-js';
import { CalendarSidebarTaskPicker } from '../shared/sidebar-task-picker';

/** The phone menu's Tasks heading opens the same immediate-selection picker in a sheet. */
export function AddSidebarTaskSheet(props: {
  ref: (element: HTMLButtonElement) => void;
}) {
  const [open, setOpen] = createSignal(false);
  let heading: HTMLButtonElement | undefined;
  const changeOpen = (value: boolean) => {
    const interaction = beginInteraction('calendar.tasks.picker');
    try {
      setOpen(value);
    } finally {
      interaction.end();
    }
    if (!value) heading?.focus();
  };
  return (
    <>
      <Button
        ref={(element) => {
          heading = element;
          props.ref(element);
        }}
        variant="ghost"
        class="justify-between"
        onClick={() => changeOpen(true)}
        aria-haspopup="dialog"
        aria-expanded={open()}
      >
        <span>{t('calendar.tasks')}</span>
        <span class="ml-auto text-xs font-normal text-ink-muted">
          {t('calendar.tasksAssignedToMe')}
        </span>
        <PlusIcon class="size-4" />
      </Button>
      <PickerSheet.Root open={open()} onCancel={() => changeOpen(false)}>
        <MobileDrawer.Title class="px-4 pt-4 text-base font-medium">
          {t('calendar.addSidebarTask')}
        </MobileDrawer.Title>
        <PickerSheet.Body>
          <CalendarSidebarTaskPicker onClose={() => changeOpen(false)} />
        </PickerSheet.Body>
      </PickerSheet.Root>
    </>
  );
}
