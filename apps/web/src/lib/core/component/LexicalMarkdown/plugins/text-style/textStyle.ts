import { $isHeadingNode } from '@lexical/rich-text';
import { $patchStyleText } from '@lexical/selection';
import { $findMatchingParent } from '@lexical/utils';
import {
  HIGHLIGHT_COLOR_PROPERTY,
  type HighlightColorToken,
  highlightColorStyleValue,
  parseHighlightColorStyleValue,
  parseTextColorStyleValue,
  readStyleProperty,
  readTextStyleColors,
  TEXT_COLOR_PROPERTY,
  type TextAlignment,
  type TextColorToken,
  textColorStyleValue,
} from '@macro-inc/lexical-core/textStyle';
import {
  $isElementNode,
  $isParagraphNode,
  $isRootOrShadowRoot,
  $isTextNode,
  type ElementNode,
  type LexicalNode,
  type RangeSelection,
  TEXT_TYPE_TO_FORMAT,
  type TextNode,
} from 'lexical';

/** A value shared by every part of a selection, or `mixed` when they differ. */
export type SelectionValue<T> = T | 'mixed';

export type SelectionTextStyle = {
  /** Null is the default text color. */
  color: SelectionValue<TextColorToken | null>;
  /** Null is no highlight. */
  highlight: SelectionValue<HighlightColorToken | null>;
};

/**
 * The text nodes a range selection covers, without the edge nodes it only
 * touches at their end or start.
 */
function $selectedTextNodes(selection: RangeSelection): TextNode[] {
  const [start, end] = selection.isBackward()
    ? [selection.focus, selection.anchor]
    : [selection.anchor, selection.focus];
  return selection.getNodes().filter((node): node is TextNode => {
    if (!$isTextNode(node)) return false;
    if (
      start.type === 'text' &&
      start.key === node.getKey() &&
      start.offset === node.getTextContentSize() &&
      !(end.key === node.getKey() && end.offset === start.offset)
    ) {
      return false;
    }
    if (end.type === 'text' && end.key === node.getKey() && end.offset === 0) {
      return end.key === start.key && start.offset === 0;
    }
    return true;
  });
}

function sharedValue<T>(values: T[]): SelectionValue<T> | undefined {
  if (values.length === 0) return undefined;
  const [first, ...rest] = values;
  return rest.every((value) => value === first) ? first : 'mixed';
}

/**
 * The text color and highlight of a selection. A caret reports what the text
 * typed next gets.
 */
export function $getSelectionTextStyle(
  selection: RangeSelection
): SelectionTextStyle {
  if (selection.isCollapsed()) {
    return {
      color: parseTextColorStyleValue(
        readStyleProperty(selection.style, TEXT_COLOR_PROPERTY)
      ),
      highlight: selection.hasFormat('highlight')
        ? parseHighlightColorStyleValue(
            readStyleProperty(selection.style, HIGHLIGHT_COLOR_PROPERTY)
          )
        : null,
    };
  }
  const styles = $selectedTextNodes(selection).map(readTextStyleColors);
  return {
    color: sharedValue(styles.map((style) => style.color)) ?? null,
    highlight: sharedValue(styles.map((style) => style.highlight)) ?? null,
  };
}

/** Sets the text color of a selection, or of the text typed next at a caret. */
export function $setTextColor(
  selection: RangeSelection,
  token: TextColorToken | null
) {
  $patchStyleText(selection, {
    [TEXT_COLOR_PROPERTY]: token ? textColorStyleValue(token) : null,
  });
}

/** Highlights a selection in a color, or removes its highlight with null. */
export function $setHighlight(
  selection: RangeSelection,
  token: HighlightColorToken | null
) {
  $patchStyleText(selection, {
    [HIGHLIGHT_COLOR_PROPERTY]: token ? highlightColorStyleValue(token) : null,
  });
  if (selection.isCollapsed()) {
    if (selection.hasFormat('highlight') !== (token !== null)) {
      selection.toggleFormat('highlight');
    }
    return;
  }
  selection.formatText(
    'highlight',
    token === null ? 0 : TEXT_TYPE_TO_FORMAT.highlight
  );
}

/**
 * Highlights a selection in `token`, or removes the highlight when the whole
 * selection already has that color.
 */
export function $toggleHighlight(
  selection: RangeSelection,
  token: HighlightColorToken
) {
  const current = $getSelectionTextStyle(selection).highlight;
  $setHighlight(selection, current === token ? null : token);
}

/** The inline marks clear formatting removes. Links stay. */
const CLEARED_FORMATS = [
  'bold',
  'italic',
  'underline',
  'strikethrough',
  'code',
  'highlight',
  'subscript',
  'superscript',
] as const;

/** Removes inline marks, text color and highlight from a selection. */
export function $clearFormatting(selection: RangeSelection) {
  $patchStyleText(selection, {
    [TEXT_COLOR_PROPERTY]: null,
    [HIGHLIGHT_COLOR_PROPERTY]: null,
  });
  if (selection.isCollapsed()) {
    selection.setFormat(0);
    return;
  }
  for (const format of CLEARED_FORMATS) selection.formatText(format, 0);
}

/** Paragraphs and headings take alignment; every other block ignores it. */
function $isAlignableBlock(node: LexicalNode): node is ElementNode {
  return $isParagraphNode(node) || $isHeadingNode(node);
}

/** The paragraphs and headings a selection touches. */
function $selectedAlignableBlocks(selection: RangeSelection): ElementNode[] {
  const blocks = new Map<string, ElementNode>();
  for (const node of selection.getNodes()) {
    const block = $isElementNode(node)
      ? node
      : $findMatchingParent(
          node,
          (parent): parent is ElementNode =>
            $isElementNode(parent) && !parent.isInline()
        );
    if (!block || !$isAlignableBlock(block)) continue;
    // Paragraphs in lists, quotes or table cells keep their container's flow.
    if (!$isRootOrShadowRoot(block.getParent())) continue;
    blocks.set(block.getKey(), block);
  }
  return [...blocks.values()];
}

function alignmentOf(block: ElementNode): TextAlignment {
  const format = block.getFormatType();
  if (format === 'center' || format === 'right') return format;
  return 'left';
}

/**
 * The alignment of the paragraphs and headings a selection touches, or null
 * when it touches none.
 */
export function $getSelectionAlignment(
  selection: RangeSelection
): SelectionValue<TextAlignment> | null {
  return (
    sharedValue($selectedAlignableBlocks(selection).map(alignmentOf)) ?? null
  );
}

export type TextStyleState = SelectionTextStyle & {
  /** Null when the selection touches no paragraph or heading. */
  alignment: SelectionValue<TextAlignment> | null;
};

/** The colors and alignment of the current range selection, if any. */
export function $getTextStyleState(selection: RangeSelection): TextStyleState {
  return {
    ...$getSelectionTextStyle(selection),
    alignment: $getSelectionAlignment(selection),
  };
}

/**
 * Aligns every paragraph and heading a selection touches. Lists, quotes, code
 * blocks and tables are left as they are. Returns whether anything changed.
 */
export function $setAlignment(
  selection: RangeSelection,
  alignment: TextAlignment
): boolean {
  let changed = false;
  for (const block of $selectedAlignableBlocks(selection)) {
    if (alignmentOf(block) === alignment) continue;
    block.setFormat(alignment === 'left' ? '' : alignment);
    changed = true;
  }
  return changed;
}
