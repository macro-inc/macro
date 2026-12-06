import { t } from '@app/lib/i18n';
import { MarkdownTextarea } from '@core/component/LexicalMarkdown/component/core/MarkdownTextarea';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { cn, TextField } from '@ui';
import type { LexicalEditor } from 'lexical';
import type { ComponentProps } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  calendarDescriptionToEditorHtml,
  exportCalendarDescription,
} from '../../../utils/calendar-description';
import { focusNextComposerControl } from '../../../utils/composer-focus';

export type ComposerDescriptionEditorProps = Pick<
  ComponentProps<typeof MarkdownTextarea>,
  'resolveAppLink'
> & {
  initialValue: string;
  inputRef?: (element: HTMLDivElement) => void;
  editorRef?: (editor: LexicalEditor) => void;
  minLines?: number;
  plain?: boolean;
  /** Read-only and unfilled: the text at rest, as the editor renders it. */
  resting?: boolean;
};

export function ComposerDescriptionEditor(
  props: ComposerDescriptionEditorProps
) {
  const model = useCalendarComposer();
  let loaded: string | undefined;
  let field: HTMLDivElement | undefined;
  const editor = () => (
    <MarkdownTextarea
      type="calendar"
      initialHtml={calendarDescriptionToEditorHtml(props.initialValue)}
      editable={() => !props.resting && !model.fieldIsDisabled('description')}
      onInitialized={(editor) => (loaded = exportCalendarDescription(editor))}
      onChange={(_markdown, editor) => {
        if (!editor) return;
        const value = exportCalendarDescription(editor);
        model.controller.setField(
          'description',
          value === loaded ? props.initialValue : value
        );
      }}
      resolveAppLink={props.resolveAppLink}
      captureEditor={(editor) => props.editorRef?.(editor)}
      placeholder={t('calendar.descriptionPlaceholder')}
      portalScope="local"
      // Opening the field continues the text: the caret goes to its end.
      focusCaret="rootEnd"
      // A form field: Tab and Shift+Tab move to the next or previous control
      // instead of indenting, and Escape steps out to the next control
      // instead of blurring onto the page. On touch, Escape (Android's Back)
      // only puts the keyboard away.
      onTab={() => true}
      onUnclaimedEscape={() =>
        !isTouchDevice() &&
        field !== undefined &&
        focusNextComposerControl(field)
      }
      domRef={(element) => {
        field = element;
        element.setAttribute('aria-label', t('calendar.description'));
        props.inputRef?.(element);
      }}
      class="min-h-(--composer-description-min-height) [&>[contenteditable]]:min-h-(--composer-description-min-height) w-full bg-transparent text-sm text-ink outline-none"
    />
  );
  return (
    <TextField.Surface
      data-slot="composer-text-surface"
      class={cn(
        // The text's paragraphs carry their own 6px margins.
        props.plain ? 'min-h-9 px-3 py-0' : 'px-3 py-2',
        props.resting && 'bg-transparent'
      )}
      style={{
        '--composer-description-min-height': props.plain
          ? '1.25rem'
          : props.minLines
            ? `${props.minLines * 1.25 + 0.75}rem`
            : '2.5rem',
      }}
    >
      {editor()}
    </TextField.Surface>
  );
}
