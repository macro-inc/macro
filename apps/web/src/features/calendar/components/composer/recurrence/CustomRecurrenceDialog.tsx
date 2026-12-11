import { t } from '@app/lib/i18n';
import { Button, Dialog } from '@ui';
import { createSignal, type JSX } from 'solid-js';
import type { CustomRecurrenceInput } from '../../../primitives/create-custom-recurrence';
import { isValidRecurrenceConfig } from '../../../utils/recurrence';
import { CustomRecurrence } from './CustomRecurrence';

type CustomRecurrenceDialogProps = CustomRecurrenceInput & {
  onClose: () => void;
};

/** Stage the repeat rule until Done; dismissing never modifies the composer. */
export function CustomRecurrenceDialog(props: CustomRecurrenceDialogProps) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      position="center"
      class="w-120 max-w-[calc(100vw-2rem)]"
      onEscapeKeyDown={(event) => {
        event.stopPropagation();
      }}
    >
      <CustomRecurrencePanel
        {...props}
        title={
          <Dialog.Title class="text-lg font-semibold">
            {t('calendar.customRepeat')}
          </Dialog.Title>
        }
      />
    </Dialog>
  );
}

/**
 * The dialog's body under its title: the fields, then Cancel and Done. A
 * debug page shows it in place, with its own title.
 */
export function CustomRecurrencePanel(
  props: CustomRecurrenceDialogProps & { title: JSX.Element }
) {
  const [value, setValue] = createSignal(props.value);
  const apply = () => {
    if (props.disabled || !isValidRecurrenceConfig(value())) return;
    props.onChange(value());
    props.onClose();
  };
  return (
    <div class="flex flex-col gap-4 p-5">
      {props.title}
      <CustomRecurrence
        value={value()}
        start={props.start}
        allDay={props.allDay}
        disabled={props.disabled}
        describe={props.describe}
        onChange={setValue}
      />
      <div class="flex justify-end gap-2">
        <Button variant="ghost" onClick={props.onClose}>
          {t('common.cancel')}
        </Button>
        <Button
          onClick={apply}
          disabled={props.disabled || !isValidRecurrenceConfig(value())}
        >
          {t('calendar.done')}
        </Button>
      </div>
    </div>
  );
}
