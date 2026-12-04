import { t } from '@app/lib/i18n';
import { TextField } from '@ui';
import type { Ref } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { keepTitleOnOneLine } from '../title-input';

export function ComposerTitle(
  props: {
    autofocus?: boolean;
    submitOnEnter?: boolean;
    inputRef?: Ref<HTMLTextAreaElement>;
  } = {}
) {
  const model = useCalendarComposer();
  const submitOnEnter = () => props.submitOnEnter ?? true;
  // A title is one line: on a phone, whose next controls are buttons,
  // Return puts the keyboard away instead of adding a line; where Enter
  // submits, it already has.
  const onBeforeInput = (
    event: InputEvent & { currentTarget: HTMLTextAreaElement }
  ) => {
    if (keepTitleOnOneLine(event) && !submitOnEnter())
      event.currentTarget.blur();
  };
  return (
    <TextField
      class="min-w-0 w-full"
      value={model.state().title}
      onChange={(title) => model.controller.setField('title', title)}
      disabled={model.fieldIsDisabled('title')}
    >
      <TextField.TextArea
        ref={props.inputRef}
        variant="title"
        class="rounded-md"
        rows={1}
        autoResize
        submitOnEnter={submitOnEnter()}
        enterkeyhint={submitOnEnter() ? undefined : 'done'}
        onBeforeInput={onBeforeInput}
        aria-multiline="false"
        autofocus={props.autofocus ?? !model.isEdit()}
        aria-label={t('calendar.composerTitle')}
        placeholder={t('calendar.composerNewEvent')}
      />
    </TextField>
  );
}
