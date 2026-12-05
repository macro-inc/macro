/**
 * @file Applying palette text and background colors to editor text. Colors
 * live in each TextNode's style as named CSS variables (see
 * `@macro-inc/lexical-core` text-color), so Lexical's style patching splits
 * partly selected text and carries the color into typed text.
 */
import {
  $forEachSelectedTextNode,
  $getSelectionStyleValueForProperty,
  $patchStyleText,
} from '@lexical/selection';
import { $isTableSelection } from '@lexical/table';
import { $findMatchingParent } from '@lexical/utils';
import {
  TEXT_COLOR_CSS_PROPERTY,
  type TextColor,
  type TextColorKind,
  type TextColors,
  textColorCssValue,
  textColorFromCssValue,
} from '@macro-inc/lexical-core';
import {
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $isRootNode,
  $setSelection,
  type BaseSelection,
  getStyleObjectFromCSS,
} from 'lexical';

/** A color to apply; `null` is Default, which removes that kind of color. */
export type TextColorChoice = {
  kind: TextColorKind;
  color: TextColor | null;
};

/** The colors a choice draws text with, for previews of it. */
export function choiceColors({ kind, color }: TextColorChoice): TextColors {
  if (!color) return {};
  return kind === 'text' ? { text: color } : { background: color };
}

function $colorableSelection(): BaseSelection | null {
  const selection = $getSelection();
  if ($isRangeSelection(selection) || $isTableSelection(selection)) {
    return selection;
  }
  return null;
}

/**
 * The color of one kind on the selected text: a palette color, `null` for
 * Default (none), or `'mixed'` when the text differs or holds a color outside
 * the palette. At a caret it is the color the next typed text gets.
 */
export type SelectedTextColor = TextColor | null | 'mixed';

const DEFAULT_VALUE = 'default';

export function $selectedTextColor(
  selection: BaseSelection,
  kind: TextColorKind
): SelectedTextColor {
  const property = TEXT_COLOR_CSS_PROPERTY[kind];
  // A caret's own style is what typing uses; Lexical's reader falls back to
  // the text around it once that style no longer names the property.
  const value =
    $isRangeSelection(selection) && selection.isCollapsed()
      ? (getStyleObjectFromCSS(selection.style)[property] ?? DEFAULT_VALUE)
      : $getSelectionStyleValueForProperty(selection, property, DEFAULT_VALUE);
  if (value === DEFAULT_VALUE) return null;
  return textColorFromCssValue(kind, value) ?? 'mixed';
}

/**
 * Colors the selected text, or the text typed next at a caret. Any color,
 * Default included, also removes the older Highlight format, which colors
 * replace in documents: its accent text would hide a text color, and Markdown
 * cannot nest a color inside `==`.
 */
export function $applyTextColor(choice: TextColorChoice): boolean {
  const selection = $colorableSelection();
  if (!selection) return false;

  const { kind, color } = choice;
  $patchStyleText(selection, {
    [TEXT_COLOR_CSS_PROPERTY[kind]]: color
      ? textColorCssValue(kind, color)
      : null,
  });

  $forEachSelectedTextNode((node) => {
    if (node.hasFormat('highlight')) node.toggleFormat('highlight');
  });
  if ($isRangeSelection(selection) && selection.hasFormat('highlight')) {
    selection.toggleFormat('highlight');
  }
  return true;
}

/**
 * Applies a color, or removes it when all the selected text already has it,
 * as the apply-last-color shortcut does.
 */
export function $toggleTextColor(choice: TextColorChoice): boolean {
  const selection = $colorableSelection();
  if (!selection) return false;

  const active = $selectedTextColor(selection, choice.kind) === choice.color;
  return $applyTextColor({ ...choice, color: active ? null : choice.color });
}

/**
 * Colors all the text of the block holding the caret and keeps the color for
 * what is typed next, as a slash command does. The caret stays where it was.
 */
export function $applyTextColorToBlock(choice: TextColorChoice): boolean {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return false;

  const caret = selection.clone();
  const block = $findMatchingParent(
    selection.anchor.getNode(),
    (node) => $isElementNode(node) && !node.isInline()
  );
  if ($isElementNode(block) && !$isRootNode(block)) {
    block.select(0, block.getChildrenSize());
    $applyTextColor(choice);
  }

  $setSelection(caret);
  return $applyTextColor(choice);
}
