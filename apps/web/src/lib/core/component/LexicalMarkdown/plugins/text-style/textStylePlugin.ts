import { IS_MAC } from '@core/constant/isMac';
import { mergeRegister } from '@lexical/utils';
import type {
  HighlightColorToken,
  TextAlignment,
  TextColorToken,
} from '@macro-inc/lexical-core/textStyle';
import {
  $addUpdateTag,
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_EDITOR,
  COMMAND_PRIORITY_HIGH,
  createCommand,
  FORMAT_TEXT_COMMAND,
  HISTORY_PUSH_TAG,
  KEY_DOWN_COMMAND,
  type LexicalCommand,
  type LexicalEditor,
  SKIP_SELECTION_FOCUS_TAG,
} from 'lexical';
import { match } from 'ts-pattern';
import {
  $clearFormatting,
  $getSelectionTextStyle,
  $setAlignment,
  $setHighlight,
  $setTextColor,
  $toggleHighlight,
} from './textStyle';

/** Sets the selection's text color; null restores the default. */
export const SET_TEXT_COLOR_COMMAND: LexicalCommand<TextColorToken | null> =
  createCommand('SET_TEXT_COLOR_COMMAND');

/** Highlights the selection in a color; null removes the highlight. */
export const SET_HIGHLIGHT_COMMAND: LexicalCommand<HighlightColorToken | null> =
  createCommand('SET_HIGHLIGHT_COMMAND');

/**
 * Applies the last used highlight color, or removes it when the whole
 * selection already has it.
 */
export const TOGGLE_LAST_HIGHLIGHT_COMMAND: LexicalCommand<void> =
  createCommand('TOGGLE_LAST_HIGHLIGHT_COMMAND');

/** Aligns the paragraphs and headings the selection touches. */
export const SET_ALIGNMENT_COMMAND: LexicalCommand<TextAlignment> =
  createCommand('SET_ALIGNMENT_COMMAND');

/** Removes inline marks and colors from the selection. */
export const CLEAR_FORMATTING_COMMAND: LexicalCommand<void> = createCommand(
  'CLEAR_FORMATTING_COMMAND'
);

type TextStylePluginProps = {
  /** The highlight color Shift Mod H applies. */
  lastHighlight: () => HighlightColorToken;
  /** Called with each highlight color a person picks. */
  setLastHighlight: (token: HighlightColorToken) => void;
};

/**
 * The range selection a style command applies to. Each change gets its own
 * undo step rather than merging with the pick before it, and a pick from a
 * menu leaves focus in the menu.
 */
function $styleSelection() {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return null;
  $addUpdateTag(HISTORY_PUSH_TAG);
  $addUpdateTag(SKIP_SELECTION_FOCUS_TAG);
  return selection;
}

const isModKey = (e: KeyboardEvent) => (IS_MAC ? e.metaKey : e.ctrlKey);

/** Shift Mod L, E and R align left, center and right. */
function alignmentForKey(e: KeyboardEvent): TextAlignment | null {
  if (!e.shiftKey || !isModKey(e) || e.altKey) return null;
  return match(e.code)
    .with('KeyL', () => 'left' as const)
    .with('KeyE', () => 'center' as const)
    .with('KeyR', () => 'right' as const)
    .otherwise(() => null);
}

function registerTextStylePlugin(
  editor: LexicalEditor,
  props: TextStylePluginProps
) {
  return mergeRegister(
    editor.registerCommand(
      SET_TEXT_COLOR_COMMAND,
      (token) => {
        const selection = $styleSelection();
        if (!selection) return false;
        $setTextColor(selection, token);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    ),
    editor.registerCommand(
      SET_HIGHLIGHT_COMMAND,
      (token) => {
        const selection = $styleSelection();
        if (!selection) return false;
        if (token) props.setLastHighlight(token);
        $setHighlight(selection, token);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    ),
    editor.registerCommand(
      TOGGLE_LAST_HIGHLIGHT_COMMAND,
      () => {
        const selection = $styleSelection();
        if (!selection) return false;
        $toggleHighlight(selection, props.lastHighlight());
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    ),
    editor.registerCommand(
      SET_ALIGNMENT_COMMAND,
      (alignment) => {
        const selection = $styleSelection();
        if (!selection) return false;
        $setAlignment(selection, alignment);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    ),
    // The plain highlight toggle (format menus) removes any highlight with
    // its color, and otherwise applies the last used one.
    editor.registerCommand(
      FORMAT_TEXT_COMMAND,
      (format) => {
        if (format !== 'highlight') return false;
        const selection = $styleSelection();
        if (!selection) return false;
        const current = $getSelectionTextStyle(selection).highlight;
        const highlighted = current !== null && current !== 'mixed';
        $setHighlight(selection, highlighted ? null : props.lastHighlight());
        return true;
      },
      COMMAND_PRIORITY_HIGH
    ),
    // Above the shared format shortcuts, whose Mod H and Mod E checks ignore
    // Shift.
    editor.registerCommand(
      KEY_DOWN_COMMAND,
      (e) => {
        if (!$isRangeSelection($getSelection())) return false;
        if (e.code === 'KeyH' && e.shiftKey && isModKey(e) && !e.altKey) {
          e.preventDefault();
          e.stopPropagation();
          return editor.dispatchCommand(
            TOGGLE_LAST_HIGHLIGHT_COMMAND,
            undefined
          );
        }
        const alignment = alignmentForKey(e);
        if (!alignment) return false;
        e.preventDefault();
        e.stopPropagation();
        return editor.dispatchCommand(SET_ALIGNMENT_COMMAND, alignment);
      },
      COMMAND_PRIORITY_HIGH
    ),
    editor.registerCommand(
      CLEAR_FORMATTING_COMMAND,
      () => {
        const selection = $styleSelection();
        if (!selection) return false;
        $clearFormatting(selection);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    )
  );
}

/**
 * Text color, highlight color and paragraph alignment: the commands the
 * selection toolbar dispatches and their shortcuts (Shift Mod H for the last
 * used highlight, Shift Mod L, E and R to align).
 */
export function textStylePlugin(props: TextStylePluginProps) {
  return (editor: LexicalEditor) => registerTextStylePlugin(editor, props);
}
