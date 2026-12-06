import {
  type ElementTransformer,
  HEADING,
  type TextMatchTransformer,
} from '@lexical/markdown';
import { $isHeadingNode } from '@lexical/rich-text';
import { $createTextNode, $isParagraphNode } from 'lexical';
import { isStoredTextAlignment, TEXT_ALIGNMENTS } from '../textStyle';
import type { ConversionOnlyTransformer } from './transformers';

const ALIGNMENT_COMMENT = new RegExp(
  String.raw` ?<!-- align: (${TEXT_ALIGNMENTS.join('|')}) -->(?=\\?[ \t]*$)`
);

function createTextAlignmentImporter(
  applyAlignment: boolean
): ConversionOnlyTransformer<TextMatchTransformer> {
  return {
    conversionOnly: true,
    dependencies: [],
    importRegExp: ALIGNMENT_COMMENT,
    regExp: ALIGNMENT_COMMENT,
    replace: (node, [, alignment]) => {
      const parent = node.getParent();
      if (
        applyAlignment &&
        ($isParagraphNode(parent) || $isHeadingNode(parent)) &&
        isStoredTextAlignment(alignment)
      ) {
        parent.setFormat(alignment);
        if ($isParagraphNode(parent) && parent.getChildrenSize() === 1) {
          // A comment by itself encodes an empty aligned paragraph. Keep it
          // through the importer's empty-paragraph cleanup.
          parent.append($createTextNode(''));
          node.setTextContent('');
          return node;
        }
      }
      node.remove();
    },
    type: 'text-match',
  };
}

export const IGNORE_TEXT_ALIGNMENT = createTextAlignmentImporter(false);

const TEXT_ALIGNMENT_EXPORTER: ConversionOnlyTransformer<ElementTransformer> = {
  conversionOnly: true,
  dependencies: [],
  export: (node, exportChildren, selection) => {
    if (!$isParagraphNode(node) && !$isHeadingNode(node)) return null;
    const alignment = node.getFormatType();
    if (!isStoredTextAlignment(alignment)) return null;

    const content = $isParagraphNode(node)
      ? exportChildren(node)
      : (HEADING.export(node, exportChildren, selection) ?? '');
    const marker = `<!-- align: ${alignment} -->`;
    if (!content) return `\n${marker}\n`;

    // The first line establishes the block before Lexical joins continuation
    // lines to the same paragraph. Keep any hard-break suffix before its LF.
    return content.replace(
      /^[^\n]*?(?=\\\n| {2,}\n|\n|$)/,
      (line) => `${line} ${marker}`
    );
  },
  regExp: /$a/,
  replace: () => false,
  type: 'element',
};

export const TEXT_ALIGNMENT_TRANSFORMERS = [
  TEXT_ALIGNMENT_EXPORTER,
  createTextAlignmentImporter(true),
];
