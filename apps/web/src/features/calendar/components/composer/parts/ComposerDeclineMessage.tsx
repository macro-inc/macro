import { t } from '@app/lib/i18n';
import { cn, TextField } from '@ui';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { ComposerRowIconSlot, useComposerRowIcon } from '../rows/ComposerRow';

/**
 * The out-of-office decline message. On desktop the field takes its row's
 * icon, so its fill and hover span the row as the decline menu above does.
 */
export function ComposerDeclineMessage(props: { sheet?: boolean }) {
  const model = useCalendarComposer();
  const icon = props.sheet ? undefined : useComposerRowIcon();
  const textArea = () => (
    <TextField.TextArea
      autoResize
      rows={2}
      variant={props.sheet ? undefined : 'embedded'}
      class={props.sheet ? undefined : 'min-h-0 py-0'}
      aria-label={t('calendar.declineMessage')}
      placeholder={t('calendar.declineMessage')}
    />
  );
  return (
    <TextField
      value={model.state().outOfOffice?.declineMessage ?? ''}
      disabled={model.fieldIsDisabled('outOfOffice')}
      onChange={(declineMessage) => {
        const current = model.state().outOfOffice;
        if (!current || model.fieldIsDisabled('outOfOffice')) return;
        model.controller.setOutOfOffice({ ...current, declineMessage });
      }}
    >
      <Show when={!props.sheet} fallback={textArea()}>
        <TextField.Surface
          // A press on the icon or the box's edge keeps the caret in the field.
          onMouseDown={(event) => {
            const field = event.currentTarget.querySelector('textarea');
            if (!field || event.target === field) return;
            if (!event.currentTarget.contains(event.target as Node)) return;
            event.preventDefault();
            field.focus();
          }}
          class={cn(
            'flex min-h-0 items-start gap-2 px-3 py-2 keyboard:has-focus-visible:border-transparent not-touch:has-enabled:hover:overlay-button-tertiary-hover',
            icon && '-ml-3 w-[calc(100%+--spacing(3))]'
          )}
        >
          <Show when={icon}>
            {(icon) => <ComposerRowIconSlot icon={icon()()} />}
          </Show>
          {textArea()}
        </TextField.Surface>
      </Show>
    </TextField>
  );
}
