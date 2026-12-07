import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { TextField } from '@ui';
import { keepTitleOnOneLine } from './title-input';

/** The event title field shared by full and embedded event composers. */
export function EventTitleInput(props: {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  autofocus?: boolean;
}) {
  return (
    <TextField
      class="w-full"
      value={props.value}
      onChange={props.onChange}
      disabled={props.disabled}
    >
      <TextField.TextArea
        variant="title"
        rows={1}
        autoResize
        submitOnEnter
        enterkeyhint={isTouchDevice() ? 'done' : undefined}
        aria-multiline="false"
        onBeforeInput={keepTitleOnOneLine}
        placeholder={t('calendar.addTitle')}
        aria-label={t('calendar.composerTitle')}
        autofocus={props.autofocus}
      />
    </TextField>
  );
}
