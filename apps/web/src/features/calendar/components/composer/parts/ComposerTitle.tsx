import { t } from '@app/lib/i18n';
import { TextField } from '@ui';
import type { Ref } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { isLineBreakInput, singleLineTitle } from '../event-form-model';

export function ComposerTitle(
  props: {
    autofocus?: boolean;
    submitOnEnter?: boolean;
    inputRef?: Ref<HTMLTextAreaElement>;
  } = {}
) {
  const model = useCalendarComposer();
  const submitOnEnter = () => props.submitOnEnter ?? true;
  // A title is one line, so it never takes the line break Return would add:
  // where Enter submits it already has, and on a phone, whose next controls
  // are buttons, Return puts the keyboard away. Shift+Enter adds nothing.
  const takeLineBreak = (
    event: InputEvent & { currentTarget: HTMLTextAreaElement }
  ) => {
    if (!isLineBreakInput(event)) return;
    event.preventDefault();
    if (!submitOnEnter()) event.currentTarget.blur();
  };
  return (
    <TextField
      class="min-w-0 w-full"
      value={model.state().title}
      onChange={(title) =>
        model.controller.setField('title', singleLineTitle(title))
      }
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
        onBeforeInput={takeLineBreak}
        autofocus={props.autofocus ?? !model.isEdit()}
        aria-label={t('calendar.composerTitle')}
        placeholder={t('calendar.composerNewEvent')}
      />
    </TextField>
  );
}
