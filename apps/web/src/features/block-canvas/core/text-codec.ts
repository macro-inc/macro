import {
  canLabel,
  type GraphicsDocument,
  type RichText,
} from '@macro-inc/graphics';
import type { SerializedEditorState } from 'lexical';

export {
  plainRichText,
  richTextPlainText,
  type TextAlign,
  validCanvasText,
} from '@macro-inc/lexical-core/canvas-text';

import {
  plainRichText,
  type TextAlign,
  validCanvasText,
} from '@macro-inc/lexical-core/canvas-text';

/** Lexical's text format bits. */
const BOLD = 1;
const ITALIC = 2;

/** Plain lines of text, every one in bold or italic as asked. */
export function styledRichText(
  text: string,
  style: { bold?: boolean; italic?: boolean }
): RichText {
  const format = (style.bold ? BOLD : 0) | (style.italic ? ITALIC : 0);
  const state = JSON.parse(plainRichText(text)) as {
    root: { children: { children: { format: number }[] }[] };
  };
  for (const paragraph of state.root.children)
    for (const leaf of paragraph.children) leaf.format = format;
  return JSON.stringify(state);
}

/** A pending picker query is ordinary text outside the active editor. */
export function serializeCanvasTextState(
  state: SerializedEditorState
): RichText {
  return JSON.stringify(state, (_key, value: unknown) =>
    value !== null &&
    typeof value === 'object' &&
    'type' in value &&
    value.type === 'inline-search'
      ? { ...value, type: 'text' }
      : value
  );
}

/** Graphics validates geometry; this host validates its editor payloads on import. */
export function validCanvasTextDocument(document: GraphicsDocument): boolean {
  return Object.values(document.items).every((item) => {
    if (item.type === 'text') return validCanvasText(item.geometry.content);
    return (
      !canLabel(item) ||
      !item.geometry.label ||
      validCanvasText(item.geometry.label.content)
    );
  });
}

type TextNode = { type?: unknown; format?: unknown; children?: unknown };

/** Editors save lists as `task-list` (TaskListNode); older text has `list`. */
const isList = (node: TextNode) =>
  node?.type === 'list' || node?.type === 'task-list';

/**
 * The blocks an alignment applies to, in the parsed text: the top ones, and
 * list items, at any depth of nesting. Changing them changes the text.
 */
function alignedBlocks(content: RichText): {
  state: SerializedEditorState;
  blocks: TextNode[];
} {
  const state = JSON.parse(content) as SerializedEditorState;
  const blocks: TextNode[] = [];
  const visit = (nodes: unknown) => {
    if (!Array.isArray(nodes)) return;
    for (const node of nodes as TextNode[]) {
      if (!node || typeof node !== 'object' || !Array.isArray(node.children))
        continue;
      blocks.push(node);
      if (isList(node)) visit(node.children);
      else if (node.type === 'listitem') visit(node.children.filter(isList));
    }
  };
  visit(state.root.children);
  return { state, blocks };
}

const ALIGN_OF: Record<string, TextAlign> = {
  '': 'left',
  left: 'left',
  start: 'left',
  center: 'center',
  right: 'right',
  end: 'right',
};

/**
 * A list, or an item holding only a nested list: it holds lines but none of
 * its own. Lexical aligns the items of a list it makes and leaves the list
 * itself unaligned, so these have no say in how the text is aligned.
 */
const holdsOnlyLists = (node: TextNode) =>
  isList(node) ||
  (node.type === 'listitem' &&
    Array.isArray(node.children) &&
    node.children.length > 0 &&
    (node.children as TextNode[]).every(isList));

/** How the text is aligned, when every block agrees; else undefined. */
export function richTextAlign(content: RichText): TextAlign | undefined {
  const aligns = new Set(
    alignedBlocks(content)
      .blocks.filter((node) => !holdsOnlyLists(node))
      .map((node) =>
        typeof node.format === 'string' && Object.hasOwn(ALIGN_OF, node.format)
          ? ALIGN_OF[node.format]
          : undefined
      )
  );
  return aligns.size === 1 ? [...aligns][0] : undefined;
}

/** The text with every block aligned the same way. */
export function withRichTextAlign(
  content: RichText,
  align: TextAlign
): RichText {
  const { state, blocks } = alignedBlocks(content);
  for (const block of blocks) block.format = align;
  return serializeCanvasTextState(state);
}
