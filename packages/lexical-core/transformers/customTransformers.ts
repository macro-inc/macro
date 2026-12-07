import { $isLinkNode } from '@lexical/link';
import { $isListNode } from '@lexical/list';
import {
  CHECK_LIST,
  CODE,
  type ElementTransformer,
  HIGHLIGHT,
  INLINE_CODE,
  LINK,
  ORDERED_LIST,
  type TextMatchTransformer,
  TRANSFORMERS,
  type Transformer,
  UNORDERED_LIST,
} from '@lexical/markdown';
import { $isHeadingNode } from '@lexical/rich-text';
import { $unwrapNode } from '@lexical/utils';
import { $isElementNode, type ElementNode, type LexicalNode } from 'lexical';
import { isAllowedLinkUrl } from '../utils/link-url';
import {
  ESCAPED_MARKDOWN_PUNCTUATION,
  EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS,
  HTML_TEXT_FORMAT_TRANSFORMERS,
} from './htmlTextFormats';
import {
  MARKDOWN_CODE_BLOCK,
  maskInlineCode,
  NATIVE_INLINE_CODE,
} from './inlineCode';

const customTransformer = (
  original: ElementTransformer
): ElementTransformer => {
  return {
    ...original,
    replace: (
      parentNode: ElementNode,
      children: LexicalNode[],
      match: string[],
      isImport: boolean
    ): false | void => {
      if (
        parentNode &&
        $isElementNode(parentNode) &&
        $isHeadingNode(parentNode)
      ) {
        return false;
      }
      if (original === ORDERED_LIST) {
        const nextNode = parentNode.getNextSibling();
        const start = Number(match[2]);

        if (
          Number.isFinite(start) &&
          $isListNode(nextNode) &&
          nextNode.getListType() === 'number'
        ) {
          nextNode.setStart(start);
        }
      }
      original.replace(parentNode, children, match, isImport);
    },
  };
};

const orderedListTransformer = customTransformer(ORDERED_LIST);

/** Enter on `6.` (no trailing space) still starts an ordered list at 6. */
export const ORDERED_LIST_ENTER: ElementTransformer = {
  ...orderedListTransformer,
  regExp: /^(\s*)(\d{1,})\.$/,
};

const LINK_SYNTAX =
  /(?:\[([\s\S]+?)\])(?:\((?:([^()\s]+)(?:\s"((?:[^"]*\\")*[^"]*)"\s*)?)\))/d;

class LinkImportRegExp extends RegExp {
  override exec(source: string): RegExpExecArray | null {
    if (!source.includes('[')) return null;
    const masked = maskInlineCode(source);
    const match = LINK_SYNTAX.exec(masked);
    if (!match?.indices || masked === source) return match;
    // Match link delimiters outside code and give the importer the raw label.
    for (const [index, bounds] of match.indices.entries()) {
      if (bounds) match[index] = source.slice(...bounds);
    }
    match.input = source;
    return match;
  }
}

/**
 * Lexical's `[text](url)` link, kept as its text when the URL is one a link may
 * not open, such as `javascript:`. The URL is checked after Lexical has
 * unescaped it, as the link would hold it.
 */
const MARKDOWN_LINK: TextMatchTransformer = {
  ...LINK,
  importRegExp: new LinkImportRegExp(LINK_SYNTAX.source),
  replace: (textNode, match) => {
    const label = match[1];
    const maskedLabel = maskInlineCode(label);
    const linkTextNode = LINK.replace?.(textNode, [
      match[0],
      maskedLabel,
      ...match.slice(2),
    ]);
    if (!linkTextNode) return linkTextNode;
    if (maskedLabel !== label) {
      // Lexical counts nested brackets in the label. Restore the literal code
      // after it has resolved the link and any unmatched opening brackets.
      linkTextNode.setTextContent(
        label.slice(-linkTextNode.getTextContentSize())
      );
    }
    linkTextNode.setStyle(textNode.getStyle());
    const linkNode = linkTextNode.getParent();
    if ($isLinkNode(linkNode) && !isAllowedLinkUrl(linkNode.getURL())) {
      $unwrapNode(linkNode);
    }
    return linkTextNode;
  },
};

/** Lexical's own Markdown transformers; use these instead of its `TRANSFORMERS`. */
export const STANDARD_TRANSFORMERS: Transformer[] = [
  ...TRANSFORMERS.map((transformer) => {
    if (transformer === LINK) return MARKDOWN_LINK;
    if (transformer === CODE) return MARKDOWN_CODE_BLOCK;
    return transformer === INLINE_CODE ? NATIVE_INLINE_CODE : transformer;
  }),
  ESCAPED_MARKDOWN_PUNCTUATION,
];

export const EXTERNAL_STANDARD_TRANSFORMERS = STANDARD_TRANSFORMERS.filter(
  (transformer) => transformer !== HIGHLIGHT
);

const CUSTOM_LIST_TRANSFORMERS = [
  orderedListTransformer,
  customTransformer(CHECK_LIST),
  customTransformer(UNORDERED_LIST),
];

function withCustomLists(transformers: Transformer[]) {
  return [
    ...transformers.filter(
      (t) => t !== CHECK_LIST && t !== ORDERED_LIST && t !== UNORDERED_LIST
    ),
    ...CUSTOM_LIST_TRANSFORMERS,
  ];
}

export const CUSTOM_TRANSFORMERS: Transformer[] = [
  ...HTML_TEXT_FORMAT_TRANSFORMERS,
  ...withCustomLists(STANDARD_TRANSFORMERS),
];

export const EXTERNAL_CUSTOM_TRANSFORMERS: Transformer[] = [
  ...EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS,
  ...withCustomLists(EXTERNAL_STANDARD_TRANSFORMERS),
];
