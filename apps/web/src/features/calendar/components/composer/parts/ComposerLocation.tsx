import { t } from '@app/lib/i18n';
import { cn, TextField } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

export function ComposerLocation(
  props: {
    inputRef?: (element: HTMLTextAreaElement) => void;
    rows?: number;
    plain?: boolean;
  } = {}
) {
  const model = useCalendarComposer();
  return (
    <TextField
      value={model.state().location}
      onChange={(location) => model.controller.setField('location', location)}
      disabled={model.fieldIsDisabled('location')}
      class="w-full"
    >
      <TextField.Surface
        class={cn(
          'rounded-md bg-control px-3 py-1 shadow-none focus-within:bg-active keyboard:has-focus-visible:border-edge-muted',
          props.plain && 'min-h-8'
        )}
      >
        <TextField.TextArea
          variant="embedded"
          rows={props.rows ?? 1}
          autoResize
          class={props.plain ? 'min-h-8 max-h-18 overflow-y-auto' : undefined}
          ref={props.inputRef}
          aria-label={t('calendar.location')}
          placeholder={t('calendar.addLocation')}
        />
      </TextField.Surface>
    </TextField>
  );
}
