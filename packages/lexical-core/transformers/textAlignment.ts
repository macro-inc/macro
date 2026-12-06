import { $isListNode } from '@lexical/list';
import {
  CHECK_LIST,
  type ElementTransformer,
  HEADING,
  ORDERED_LIST,
  QUOTE,
  UNORDERED_LIST,
} from '@lexical/markdown';
import { $isHeadingNode, $isQuoteNode } from '@lexical/rich-text';
import {
  $createTextNode,
  $isParagraphNode,
  $isRootNode,
  $isTextNode,
} from 'lexical';
import { isStoredTextAlignment, TEXT_ALIGNMENTS } from '../textStyle';
import type { ConversionOnlyTransformer } from './transformers';

const ALIGNMENT_PREFIX = '<!-- md-align: ';
const ALIGNMENT_COMMENT = new RegExp(
  String.raw` ?${ALIGNMENT_PREFIX}(${TEXT_ALIGNMENTS.join('|')}) -->(\\?[ \t]*)$`
);
const NON_PARAGRAPH_BLOCKS = [QUOTE, CHECK_LIST, ORDERED_LIST, UNORDERED_LIST];

function alignmentComment(line: string) {
  const match = ALIGNMENT_COMMENT.exec(line);
  if (!match || /(?<!\\)(?:\\\\)*\\$/.test(line.slice(0, match.index))) {
    return null;
  }
  return match;
}

function escapeLiteralAlignment(content: string): string {
  return content
    .split('\n')
    .map((line) => {
      const marker = alignmentComment(line);
      if (!marker) return line;
      return line.slice(0, marker.index) + marker[0].replace('<', '&#60;');
    })
    .join('\n');
}

function createTextAlignmentTransformer(
  storeAlignment: boolean
): ConversionOnlyTransformer<ElementTransformer> {
  return {
    conversionOnly: true,
    dependencies: [],
    export: (node, exportChildren, selection) => {
      if (!$isParagraphNode(node) && !$isHeadingNode(node)) return null;
      const alignment = node.getFormatType();
      const aligned = storeAlignment && isStoredTextAlignment(alignment);
      if (!aligned && !node.getTextContent().includes(ALIGNMENT_PREFIX)) {
        return null;
      }

      const content = $isParagraphNode(node)
        ? exportChildren(node)
        : (HEADING.export(node, exportChildren, selection) ?? '');
      const escaped = escapeLiteralAlignment(content);
      if (!aligned) return escaped;

      const marker = `${ALIGNMENT_PREFIX}${alignment} -->`;
      if (!escaped) return `\n${marker}\n`;

      // Keep a hard-break suffix at the end of the first source line.
      return escaped.replace(
        /^[^\n]*?(?=\\\n| {2,}\n|\n|$)/,
        (line) => `${line} ${marker}`
      );
    },
    // Match without consuming the line. Earlier block transformers and every
    // inline transformer otherwise see the original source, including escapes.
    regExp: storeAlignment
      ? new RegExp(`^(?=.*${ALIGNMENT_COMMENT.source})`)
      : /$a/,
    replace: (block, [node], _match, isImport) => {
      if (!isImport || !$isRootNode(block.getParent()) || !$isTextNode(node)) {
        return false;
      }

      const source = node.getTextContent();
      const marker = alignmentComment(source);
      if (!marker || !isStoredTextAlignment(marker[1])) return false;
      const heading = HEADING.regExp.exec(source);
      const previous = block.getPreviousSibling();
      if (
        !heading &&
        (NON_PARAGRAPH_BLOCKS.some(({ regExp }) => regExp.test(source)) ||
          (($isListNode(previous) || $isQuoteNode(previous)) &&
            previous.getTextContentSize() > 0))
      ) {
        return false;
      }

      const content = source.slice(0, marker.index) + marker[2];
      if (heading) {
        node.setTextContent(content.slice(heading[0].length));
        HEADING.replace(block, [node], heading, true);
        const parent = node.getParent();
        if ($isHeadingNode(parent)) parent.setFormat(marker[1]);
      } else {
        block.setFormat(marker[1]);
        node.setTextContent(content);
        if (!content) block.append($createTextNode(''));
      }
    },
    type: 'element',
  };
}

export const TEXT_ALIGNMENT_TRANSFORMER = createTextAlignmentTransformer(true);
export const ESCAPE_LITERAL_ALIGNMENT = createTextAlignmentTransformer(false);
