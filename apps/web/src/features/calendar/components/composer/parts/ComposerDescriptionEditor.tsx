import { t } from '@app/lib/i18n';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import type { MentionLinkResolver } from '@core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin';
import { setEditorStateFromHtml } from '@core/component/LexicalMarkdown/utils/setEditorStateFromHtml';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { cn, TextField } from '@ui';
import { CLEAR_HISTORY_COMMAND } from 'lexical';
import { Show, untrack } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  calendarDescriptionToEditorHtml,
  exportCalendarDescription,
} from '../../../utils/calendar-description';
import { focusNextComposerControl } from '../../../utils/composer-focus';
import { ComposerRowIconSlot, useComposerRowIcon } from '../rows/ComposerRow';

export type ComposerDescriptionEditorProps = {
  initialValue: string;
  resolveAppLink?: MentionLinkResolver;
  /** Unfilled: the text at rest. It stays editable, so focusing it edits. */
  resting?: boolean;
  /**
   * A phone sheet's row: the text starts on the row's value column and, as
   * the sheet's other text, takes no fill while editing; the caret shows it.
   */
  sheet?: boolean;
};

/**
 * The description, on the app's markdown editor like the task and project
 * composers. The provider stores HTML, so the editor loads and exports HTML.
 */
export function ComposerDescriptionEditor(
  props: ComposerDescriptionEditorProps
) {
  const model = useCalendarComposer();
  // The draft's text when this editor loaded it, and that text as the editor
  // exports it: editing back to the export restores the text as it was.
  const original = untrack(() => props.initialValue);
  let loaded: string | undefined;
  let field: HTMLDivElement | undefined;
  const config = buildConfig('calendar')
    .withAppLinkResolver(props.resolveAppLink)
    .withMentions()
    .withEmojis()
    .withLinks()
    .withCode()
    .withHistory()
    // Opening the field continues the text: the caret goes to its end.
    .withRestoreFocus('rootEnd')
    .onChange(() => {
      const value = exportCalendarDescription(config.lexical);
      model.controller.setField(
        'description',
        value === loaded ? original : value
      );
    })
    // A form field: Tab and Shift+Tab move to the next or previous control
    // instead of indenting.
    .onTab(() => true)
    // Escape steps out to the next control instead of blurring onto the
    // page, once no menu in the editor claims it. On touch, Escape
    // (Android's Back) only puts the keyboard away.
    .onEscape(() => {
      if (config.controls.isInlineMenuOpen() || isTouchDevice()) return false;
      return field !== undefined && focusNextComposerControl(field);
    });
  // The row's icon sits inside the field, so its fill and hover span it.
  const icon = useComposerRowIcon();
  return (
    <TextField.Surface
      data-disabled={model.fieldIsDisabled('description') || undefined}
      // A press on the icon or the field's edge edits too, as on the
      // row's other controls.
      // Only presses on the field's own box: its menus portal elsewhere but
      // still bubble here through Solid, and keep their own focus.
      onMouseDown={(event) => {
        const target = event.target as Node;
        if (!field || field.contains(target)) return;
        if (!event.currentTarget.contains(target)) return;
        if (model.fieldIsDisabled('description')) return;
        event.preventDefault();
        config.lexical.focus();
      }}
      class={cn(
        icon && 'flex -ml-3 w-[calc(100%+--spacing(3))] items-start gap-2',
        // A 36px field like the location's: the editor's first and last blocks
        // add their 6px to this, so a line sits 8px in. No focus edge: the
        // caret shows focus.
        'min-h-9 px-3 py-px keyboard:has-focus-visible:border-transparent',
        !props.sheet &&
          'not-touch:not-data-disabled:hover:overlay-button-tertiary-hover',
        props.resting && 'bg-transparent',
        // 44px like the sheet's rows, the first line on the row's middle.
        props.sheet && 'min-h-11 bg-transparent px-0 py-1.5'
      )}
    >
      <Show when={icon}>
        {(icon) => <ComposerRowIconSlot icon={icon()()} editor />}
      </Show>
      <div class="min-w-0 flex-1">
        <MarkdownShell
          config={config}
          disabled={model.fieldIsDisabled('description')}
          placeholder={t('calendar.descriptionPlaceholder')}
          ariaLabel={t('calendar.description')}
          portalScope="local"
          onConnect={() => {
            const editor = config.lexical;
            // An empty description keeps the shell's empty paragraph, so the
            // caret sits on the placeholder's line.
            if (original) {
              setEditorStateFromHtml(
                editor,
                calendarDescriptionToEditorHtml(original)
              );
              editor.dispatchCommand(CLEAR_HISTORY_COMMAND, undefined);
            }
            loaded = exportCalendarDescription(editor);
          }}
          refFn={(element) => (field = element)}
          // Field text, and every block opens and closes on the paragraph's
          // 6px, so a heading or list never moves the first line or the box.
          class="w-full text-sm text-ink [&_.md>:first-child]:mt-1.5 [&_.md>:last-child]:mb-1.5"
        />
      </div>
    </TextField.Surface>
  );
}
