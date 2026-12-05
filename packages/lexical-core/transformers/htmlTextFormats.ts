import {
  TEXT_FORMAT_TRANSFORMERS,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $isTextNode,
  type LexicalNode,
  type TextFormatType,
  type TextNode,
} from 'lexical';
import {
  isTextColor,
  readTextColors,
  TEXT_COLORS,
  type TextColors,
  textColorsStyle,
} from '../utils/text-color';

type HtmlTextFormat = {
  format: TextFormatType;
  closeTag: string;
  openTag: string;
};

const HTML_TEXT_FORMATS: HtmlTextFormat[] = [
  { closeTag: '</u>', format: 'underline', openTag: '<u>' },
  { closeTag: '</sup>', format: 'superscript', openTag: '<sup>' },
  { closeTag: '</sub>', format: 'subscript', openTag: '<sub>' },
];

const MARKDOWN_TEXT_TAGS = [
  ...new Set(
    TEXT_FORMAT_TRANSFORMERS.filter(({ format }) => format.length === 1).map(
      ({ tag }) => tag
    )
  ),
].sort((left, right) => right.length - left.length);

/** Whether an odd run of backslashes precedes `index`. */
function isEscaped(text: string, index: number): boolean {
  let backslashes = 0;
  while (text[index - backslashes - 1] === '\\') backslashes++;
  return backslashes % 2 === 1;
}

function wrapInsideMarkdownTags(
  content: string,
  openingTags: string,
  closingTags: string
): string {
  let inner = content;
  let prefix = '';
  let suffix = '';

  while (inner !== '') {
    const whitespace = inner.match(/^\s+/)?.[0];
    const tag = MARKDOWN_TEXT_TAGS.find((candidate) =>
      inner.startsWith(candidate)
    );
    const boundary = whitespace ?? tag;
    if (!boundary) break;
    prefix += boundary;
    inner = inner.slice(boundary.length);
  }

  while (inner !== '') {
    const whitespace = inner.match(/\s+$/)?.[0];
    // An escaped `*` or `_` at the end is text, not a closing delimiter.
    const tag = MARKDOWN_TEXT_TAGS.find(
      (candidate) =>
        inner.endsWith(candidate) &&
        !isEscaped(inner, inner.length - candidate.length)
    );
    const boundary = whitespace ?? tag;
    if (!boundary) break;
    suffix = boundary + suffix;
    inner = inner.slice(0, -boundary.length);
  }

  // Markdown is not parsed inside inline code, so tags there would import as
  // literal text: when the innermost delimiters are a code span, the tags go
  // around it instead.
  if (prefix.endsWith('`') && suffix.startsWith('`')) {
    prefix = prefix.slice(0, -1);
    suffix = suffix.slice(1);
    inner = `\`${inner}\``;
  }

  return `${prefix}${openingTags}${inner}${closingTags}${suffix}`;
}

function htmlFormatsOf(node: TextNode): HtmlTextFormat[] {
  return HTML_TEXT_FORMATS.filter(({ format }) => node.hasFormat(format));
}

/**
 * Wraps a text node's exported Markdown in its HTML-only formats and, when
 * given, the `<span>` carrying its palette colors (outermost of the tags).
 */
function exportWithHtmlTags(
  node: TextNode,
  exportFormat: (node: TextNode, textContent: string) => string,
  colorSpan: string | null
): string {
  const formats = htmlFormatsOf(node);
  const openingTags =
    (colorSpan ?? '') + formats.map(({ openTag }) => openTag).join('');
  const closingTags =
    formats
      .toReversed()
      .map(({ closeTag }) => closeTag)
      .join('') + (colorSpan ? '</span>' : '');

  return wrapInsideMarkdownTags(
    exportFormat(node, node.getTextContent()),
    openingTags,
    closingTags
  );
}

function createHtmlTextFormatImporter({
  format,
  openTag,
}: HtmlTextFormat): TextMatchTransformer {
  const tag = openTag.slice(1, -1);
  const regExp = new RegExp(`<${tag}>(.*?)</${tag}>`, 'i');

  return {
    dependencies: [],
    importRegExp: regExp,
    regExp,
    replace: (textNode: TextNode, match: RegExpMatchArray) => {
      textNode.setTextContent(match[1]);
      if (!textNode.hasFormat(format)) {
        textNode.toggleFormat(format);
      }
      return textNode;
    },
    type: 'text-match',
  };
}

/** Imports paired HTML tags into their corresponding Lexical text formats. */
export const HTML_TEXT_FORMAT_IMPORTERS = HTML_TEXT_FORMATS.map(
  createHtmlTextFormatImporter
);

/**
 * Serializes Lexical formats whose Markdown representation uses paired HTML
 * tags. Lexical's text-format transformers only support symmetric delimiters,
 * so these formats must be handled as a text-match export instead.
 */
export const HTML_TEXT_FORMAT_EXPORTER: TextMatchTransformer = {
  dependencies: [],
  export: (node: LexicalNode, _exportChildren, exportFormat): string | null => {
    if (!$isTextNode(node)) return null;
    if (htmlFormatsOf(node).length === 0) return null;

    return exportWithHtmlTags(node, exportFormat, null);
  },
  regExp: /$a/,
  type: 'text-match',
};

export const HTML_TEXT_FORMAT_TRANSFORMERS = [
  HTML_TEXT_FORMAT_EXPORTER,
  ...HTML_TEXT_FORMAT_IMPORTERS,
];

const COLOR_NAMES = TEXT_COLORS.join('|');
const COLOR_ATTRIBUTE = `\\s+(?:color|background)="(?:${COLOR_NAMES})"`;
// Only spans whose attributes are all palette colors match, so any other
// `<span>` stays literal text.
const TEXT_COLOR_SPAN = new RegExp(
  `<span((?:${COLOR_ATTRIBUTE})+)>(.*?)</span>`
);

function colorSpanOf(colors: TextColors): string | null {
  const attributes = [
    colors.text ? ` color="${colors.text}"` : '',
    colors.background ? ` background="${colors.background}"` : '',
  ].join('');
  return attributes === '' ? null : `<span${attributes}>`;
}

function readColorAttributes(attributes: string): TextColors {
  const colors: TextColors = {};
  for (const [, name, value] of attributes.matchAll(
    /(color|background)="([a-z]+)"/g
  )) {
    if (!isTextColor(value)) continue;
    if (name === 'color') colors.text = value;
    else colors.background = value;
  }
  return colors;
}

/**
 * Text colors in internal Markdown:
 * `<span color="red" background="yellow">text</span>`, inside any Markdown
 * delimiters like the HTML-only formats. Exported only for nodes with a
 * palette color, before `HTML_TEXT_FORMAT_EXPORTER`, because Lexical uses the
 * first text-match export that returns a value. Sets without these
 * transformers (external Markdown) drop the colors and keep the text.
 */
export const TEXT_COLOR_TRANSFORMERS: TextMatchTransformer[] = [
  {
    dependencies: [],
    export: (node, _exportChildren, exportFormat) => {
      if (!$isTextNode(node)) return null;
      // Whitespace alone would export as an empty span that imports as nothing.
      if (node.getTextContent().trim() === '') return null;
      const colorSpan = colorSpanOf(readTextColors(node.getStyle()));
      if (!colorSpan) return null;

      return exportWithHtmlTags(node, exportFormat, colorSpan);
    },
    importRegExp: TEXT_COLOR_SPAN,
    regExp: TEXT_COLOR_SPAN,
    replace: (textNode, match) => {
      textNode.setTextContent(match[2]);
      textNode.setStyle(textColorsStyle(readColorAttributes(match[1])));
      return textNode;
    },
    type: 'text-match',
  },
];
