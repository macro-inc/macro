/**
 * @file Plugin that registers NODE_TRANSFORM_<NODE> commands.
 */

import { $createCodeNode, CodeNode } from '@lexical/code';
import { $createLinkNode, LinkNode } from '@lexical/link';
import {
  $createListNode,
  INSERT_CHECK_LIST_COMMAND,
  INSERT_ORDERED_LIST_COMMAND,
  INSERT_UNORDERED_LIST_COMMAND,
  ListNode,
} from '@lexical/list';
import {
  $createHeadingNode,
  $createQuoteNode,
  HeadingNode,
  QuoteNode,
} from '@lexical/rich-text';
import {
  $ensureForwardRangeSelection,
  $setBlocksType,
} from '@lexical/selection';
import type { ElementName } from '@macro-inc/lexical-core';
import {
  CalloutNode,
  CustomCodeNode,
  DetailsNode,
} from '@macro-inc/lexical-core';
import type {
  ElementNode,
  Klass,
  LexicalCommand,
  LexicalEditor,
  LexicalNode,
} from 'lexical';
import {
  $createParagraphNode,
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_EDITOR,
  createCommand,
  ParagraphNode,
} from 'lexical';
import {
  $liftSelectionOutOfCallouts,
  $turnSelectionIntoCallout,
} from '../callout/calloutSelection';
import { INSERT_TOGGLE_COMMAND } from '../toggle/togglePlugin';

createCommand();

export const NodeTransforms: Record<ElementName, () => ElementNode> = {
  paragraph: () => $createParagraphNode(),
  heading1: () => $createHeadingNode('h1'),
  heading2: () => $createHeadingNode('h2'),
  heading3: () => $createHeadingNode('h3'),
  heading4: () => $createHeadingNode('h4'),
  quote: () => $createQuoteNode(),
  code: () => $createCodeNode(),
  'custom-code': () => $createCodeNode(),
  link: () => $createLinkNode(),
  'list-bullet': () => $createListNode('bullet'),
  'list-number': () => $createListNode('number'),
  'list-check': () => $createListNode('check'),
} as const;

export type NodeTransformType = keyof typeof NodeTransforms;

/**
 * Callout and toggle wrap the selected blocks. They have no entry in
 * NodeTransforms or in the selection's element types.
 */
export type BlockTransformType = NodeTransformType | 'callout' | 'toggle';

const dependencies: Record<BlockTransformType, Klass<LexicalNode>> = {
  paragraph: ParagraphNode,
  heading1: HeadingNode,
  heading2: HeadingNode,
  heading3: HeadingNode,
  heading4: HeadingNode,
  quote: QuoteNode,
  code: CodeNode,
  'custom-code': CustomCodeNode,
  link: LinkNode,
  'list-bullet': ListNode,
  'list-number': ListNode,
  'list-check': ListNode,
  callout: CalloutNode,
  toggle: DetailsNode,
} as const;

export const NODE_TRANSFORM: LexicalCommand<BlockTransformType> =
  createCommand();

function registerNodeTransform(editor: LexicalEditor) {
  const validTransforms = new Set<BlockTransformType>();
  for (const [transform, klass] of Object.entries(dependencies)) {
    if (editor.hasNode(klass)) {
      validTransforms.add(transform as BlockTransformType);
    }
  }

  return editor.registerCommand(
    NODE_TRANSFORM,
    (transform: BlockTransformType): boolean => {
      if (!validTransforms.has(transform)) {
        console.error(
          `Tried to format ${transform} on an editor without its dependent nodes`
        );
        return false;
      }
      const selection = $getSelection();
      if (selection === null) return false;

      if (!$isRangeSelection(selection)) {
        return false;
      }

      if (transform === 'toggle') {
        return editor.dispatchCommand(INSERT_TOGGLE_COMMAND, undefined);
      }

      if (transform.includes('list')) {
        switch (transform) {
          case 'list-bullet':
            editor.dispatchCommand(INSERT_UNORDERED_LIST_COMMAND, undefined);
            break;
          case 'list-number':
            editor.dispatchCommand(INSERT_ORDERED_LIST_COMMAND, undefined);
            break;
          case 'list-check':
            editor.dispatchCommand(INSERT_CHECK_LIST_COMMAND, undefined);
            break;
        }
        return true;
      }

      // Lexical excludes a focus at a block's start, even for backward ranges.
      // Normalize a copy so the first selected block is included while the
      // editor's actual selection keeps its direction.
      const forwardSelection = selection.clone();
      $ensureForwardRangeSelection(forwardSelection);
      if (transform === 'callout') {
        return $turnSelectionIntoCallout(forwardSelection);
      }
      // Normal text inside a callout leaves it; other block types a callout
      // can't hold move out through its normalization. Lift first: retyping
      // replaces the blocks the selection points into.
      if (transform === 'paragraph') {
        $liftSelectionOutOfCallouts(forwardSelection);
      }
      $setBlocksType(forwardSelection, NodeTransforms[transform]);
      return true;
    },
    COMMAND_PRIORITY_EDITOR
  );
}

/**
 * Add node (full line of text) transforms to the Editor.
 */
export function nodeTransformPlugin() {
  return (editor: LexicalEditor) => {
    return registerNodeTransform(editor);
  };
}
