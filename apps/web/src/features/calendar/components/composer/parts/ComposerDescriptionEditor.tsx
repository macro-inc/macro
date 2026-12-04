import { t } from '@app/lib/i18n';
import { MarkdownTextarea } from '@core/component/LexicalMarkdown/component/core/MarkdownTextarea';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Scroll, TextField } from '@ui';
import { type ComponentProps, Show } from 'solid-js';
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
  minLines?: number;
  plain?: boolean;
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
      editable={() => !model.fieldIsDisabled('description')}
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
      placeholder={t('calendar.descriptionPlaceholder')}
      portalScope="local"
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
      class={
        props.plain
          ? 'min-h-0 border-0 bg-transparent px-3 py-1 shadow-none keyboard:has-focus-visible:ring-2 keyboard:has-focus-visible:ring-edge-muted'
          : undefined
      }
      style={{
        '--composer-description-min-height': props.plain
          ? '1.25rem'
          : props.minLines
            ? `${props.minLines * 1.25 + 0.75}rem`
            : '2.5rem',
      }}
    >
      <Show when={props.plain} fallback={editor()}>
        <Scroll
          fill={false}
          autoHide={false}
          class="max-h-30"
          viewportProps={{
            class: 'max-h-30',
            'data-composer-description-scroll': '',
          }}
          contentProps={{ class: 'pr-2' }}
        >
          {editor()}
        </Scroll>
      </Show>
    </TextField.Surface>
  );
}
