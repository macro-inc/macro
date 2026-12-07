import {
  TEXT_FORMAT_TRANSFORMERS,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $createTextNode,
  $isLineBreakNode,
  $isTextNode,
  type LexicalNode,
  type TextFormatType,
  type TextNode,
} from 'lexical';
import {
  DEFAULT_HIGHLIGHT_COLOR,
  HIGHLIGHT_COLOR_PROPERTY,
  highlightColorStyleValue,
  isHighlightColorToken,
  isTextColorToken,
  readTextStyleColors,
  TEXT_COLOR_PROPERTY,
  textColorStyleValue,
} from '../textStyle';
import {
  $isInlineCode,
  $isStyledInlineCode,
  isEscaped,
  maskInlineCode,
} from './inlineCode';
import { $readExportText } from './markdownExportSelection';

type HtmlTextFormat = {
  format: TextFormatType;
  closeTag: string;
  openTag: string;
};

type HtmlTagPair = Pick<HtmlTextFormat, 'openTag' | 'closeTag'>;
type ExportTextFormat = (node: TextNode, content: string) => string;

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

const LEADING_WHITESPACE = /^[^\S\r\n]+/;
const TRAILING_WHITESPACE = /[^\S\r\n]+$/;

function wrapInsideMarkdownTags(
  content: string,
  formats: readonly HtmlTagPair[],
  preserveEscapedDelimiter: boolean
): string {
  if (formats.length === 0) return content;
  let inner = content;
  let prefix = '';
  let suffix = '';

  while (inner !== '') {
    const whitespace = inner.match(LEADING_WHITESPACE)?.[0];
    const tag = MARKDOWN_TEXT_TAGS.find((candidate) =>
      inner.startsWith(candidate)
    );
    const boundary = whitespace ?? tag;
    if (!boundary) break;
    prefix += boundary;
    inner = inner.slice(boundary.length);
  }

  while (inner !== '') {
    const whitespace = inner.match(TRAILING_WHITESPACE)?.[0];
    const tag = MARKDOWN_TEXT_TAGS.find(
      (candidate) =>
        inner.endsWith(candidate) &&
        (!preserveEscapedDelimiter ||
          !isEscaped(inner, inner.length - candidate.length))
    );
    const boundary = whitespace ?? tag;
    if (!boundary) break;
    suffix = boundary + suffix;
    inner = inner.slice(0, -boundary.length);
  }

  if (!inner) return content;

  return `${prefix}${wrapWithHtmlTags(inner, formats)}${suffix}`;
}

function wrapsColor(formats: readonly HtmlTagPair[]): boolean {
  return formats.some(
    ({ closeTag }) => closeTag === '</span>' || closeTag === '</mark>'
  );
}

function wrapWithHtmlTags(
  inner: string,
  formats: readonly HtmlTagPair[]
): string {
  const openingTags = formats.map(({ openTag }) => openTag).join('');
  const closingTags = formats
    .toReversed()
    .map(({ closeTag }) => closeTag)
    .join('');

  return `${openingTags}${inner}${closingTags}`;
}

function createHtmlTextFormatImporter(
  { format, openTag, closeTag }: HtmlTextFormat,
  regExp = new RegExp(`${openTag}([^\\r\\n]*?)${closeTag}`, 'i')
): TextMatchTransformer {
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
export const HTML_TEXT_FORMAT_IMPORTERS = HTML_TEXT_FORMATS.map((format) =>
  createHtmlTextFormatImporter(format)
);

const COLOR_ATTRIBUTES = /((?:[ \t]+data-(?:color|highlight)="[^"\n]*")+)/;
const COLOR_SPAN_OPEN = new RegExp(`<span${COLOR_ATTRIBUTES.source}>`);
const COLOR_SPAN = new RegExp(
  `${COLOR_SPAN_OPEN.source}([^\\r\\n]*?)</span>`,
  'i'
);

function applyStoredColors(node: TextNode, attributes: string) {
  const color = attributes.match(/\sdata-color="([^"]*)"/i)?.[1];
  const highlight = attributes.match(/\sdata-highlight="([^"]*)"/i)?.[1];
  const styles = [];
  if (isTextColorToken(color)) {
    styles.push(`${TEXT_COLOR_PROPERTY}: ${textColorStyleValue(color)};`);
  }
  if (isHighlightColorToken(highlight)) {
    if (!node.hasFormat('highlight')) node.toggleFormat('highlight');
    const background = highlightColorStyleValue(highlight);
    if (background) styles.push(`${HIGHLIGHT_COLOR_PROPERTY}: ${background};`);
  }
  if (styles.length > 0) node.setStyle(styles.join(''));
}

const COLOR_SPAN_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: COLOR_SPAN,
  regExp: COLOR_SPAN,
  replace: (node, [, attributes, content]) => {
    node.setTextContent(content);
    applyStoredColors(node, attributes);
    return node;
  },
  type: 'text-match',
};

const MARK_FORMAT: HtmlTextFormat = {
  closeTag: '</mark>',
  format: 'highlight',
  openTag: '<mark data-highlight="true">',
};

const HIGHLIGHT_MARK_IMPORTER = createHtmlTextFormatImporter(MARK_FORMAT);

const ENTITY_SUFFIX = String.raw`#(?:\d+|x[\da-f]+);|[a-z][a-z\d]*;`;
const ENTITY_AMPERSAND = new RegExp(`&(?=${ENTITY_SUFFIX})`, 'gi');
const ESCAPED_LITERAL_ENTITY = new RegExp(`&#38;(${ENTITY_SUFFIX})`, 'i');

const LITERAL_ENTITY_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: ESCAPED_LITERAL_ENTITY,
  regExp: ESCAPED_LITERAL_ENTITY,
  replace: (node, [, suffix]) => {
    // Keep the entity spelling together in a new node so the enclosing
    // Markdown import cannot unescape it a second time.
    node.replace(
      $createTextNode(`&${suffix}`)
        .setFormat(node.getFormat())
        .setStyle(node.getStyle())
    );
  },
  type: 'text-match',
};

// A match split can send the same prefix through Lexical's final unescape
// step twice. Consume escaped Markdown punctuation in a separate node.
const ESCAPED_PUNCTUATION = /(?:\\[\\*_`~])+/;
export const ESCAPED_MARKDOWN_PUNCTUATION: TextMatchTransformer = {
  dependencies: [],
  importRegExp: ESCAPED_PUNCTUATION,
  regExp: ESCAPED_PUNCTUATION,
  replace: (node, [escaped]) => {
    node.replace(
      $createTextNode(escaped.replace(/\\(.)/g, '$1'))
        .setFormat(node.getFormat())
        .setStyle(node.getStyle())
    );
  },
  type: 'text-match',
};

// Attribute assignments contain single equals signs that can interrupt
// Lexical's delimiter scan for a surrounding ==highlight== run.
// A highlight opener may follow escaped pairs of backslashes.
const HIGHLIGHT_RUN = new RegExp(
  String.raw`(?<!=)(?<=(?<!\\)(?:\\\\)*)==(?=\S)((?:${COLOR_SPAN_OPEN.source}|\\.|=(?!=)|[^<=\\\n]|(?!${COLOR_SPAN_OPEN.source})<)+?)(?<!\s)==(?![=])`,
  'i'
);

class HighlightRunRegExp extends RegExp {
  override exec(source: string): RegExpExecArray | null {
    if (!source.includes('==')) return null;
    const masked = maskInlineCode(source);
    const match = HIGHLIGHT_RUN.exec(masked);
    if (!match) return null;
    const raw = source.slice(match.index, match.index + match[0].length);
    const groups: [string, string] = [raw, raw.slice(2, -2)];
    return Object.assign(groups, {
      index: match.index,
      input: source,
    });
  }
}

const highlightRunRegExp = new HighlightRunRegExp(HIGHLIGHT_RUN);

const HIGHLIGHT_RUN_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: highlightRunRegExp,
  regExp: highlightRunRegExp,
  replace: (node, [, content]) => {
    node.setTextContent(content);
    if (!node.hasFormat('highlight')) node.toggleFormat('highlight');
    return node;
  },
  type: 'text-match',
};

export function hasStoredTextColors(node: TextNode): boolean {
  if (node.hasFormat('code')) return false;
  const { color, highlight } = readTextStyleColors(node);
  return color !== null || highlight !== null;
}

function storedColorAttributes({
  color,
  highlight,
}: ReturnType<typeof readTextStyleColors>): string {
  return (
    (color ? ` data-color="${color}"` : '') +
    (highlight ? ` data-highlight="${highlight}"` : '')
  );
}

function getHtmlTags(node: TextNode, external: boolean) {
  const tags: HtmlTagPair[] = HTML_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  const { color, highlight } = readTextStyleColors(node);
  if (external) {
    if (highlight) tags.push(MARK_FORMAT);
  } else {
    const attributes = storedColorAttributes({
      color,
      highlight: highlight === DEFAULT_HIGHLIGHT_COLOR ? null : highlight,
    });
    if (attributes) {
      tags.push({ openTag: `<span${attributes}>`, closeTag: '</span>' });
    }
  }
  return tags;
}

function $hasStyledCodeOnLine(node: LexicalNode, previous: boolean): boolean {
  let sibling = previous ? node.getPreviousSibling() : node.getNextSibling();
  while (sibling && !$isLineBreakNode(sibling)) {
    if ($isStyledInlineCode(sibling)) return true;
    sibling = previous
      ? sibling.getPreviousSibling()
      : sibling.getNextSibling();
  }
  return false;
}

function $hasStyledCodeAtBoundary(
  node: LexicalNode | null,
  previous: boolean
): boolean {
  while (node && $isInlineCode(node)) {
    if ($isStyledInlineCode(node)) return true;
    node = previous ? node.getPreviousSibling() : node.getNextSibling();
  }
  return false;
}

function encodeCharacterReferences(text: string): string {
  return text.replace(/./gs, (character) => `&#${character.charCodeAt(0)};`);
}

function protectCodeBoundary(
  text: string,
  node: TextNode,
  tags: HtmlTagPair[]
): string {
  // The native formatter puts edge whitespace outside its delimiters.
  // Preserve its formatting when it belongs to this side of a code span.
  const content =
    node.getFormat() !== 0 || tags.length !== 0
      ? text.replace(/^\s+|\s+$/g, encodeCharacterReferences)
      : text;
  return content.replaceAll('[', '&#91;');
}

function textExportView(
  node: TextNode,
  content: string,
  previousIsCode: boolean,
  nextIsCode: boolean
): TextNode {
  return new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'getPreviousSibling' && previousIsCode) return () => null;
      if (key === 'getNextSibling' && nextIsCode) return () => null;
      // The selected text has already been sliced, before encoding entities.
      if (key === 'isSelected') return () => false;
      if (key === 'getTextContent') return () => content;
      return Reflect.get(target, key, receiver);
    },
  });
}

function exportNativeText(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string | null {
  const tags = getHtmlTags(node, external);
  const colored = wrapsColor(tags);
  const highlighted = node.hasFormat('highlight');
  const previous = node.getPreviousSibling();
  const next = node.getNextSibling();
  const previousIsCode = $isInlineCode(previous);
  const nextIsCode = $isInlineCode(next);
  const touchesCode = previousIsCode || nextIsCode;
  if (tags.length === 0 && !highlighted && !touchesCode) return null;

  const styledCodeBoundary =
    $hasStyledCodeAtBoundary(previous, true) ||
    $hasStyledCodeAtBoundary(next, false);
  let content = $readExportText(node);
  if (!content) return '';
  if (colored || highlighted || styledCodeBoundary) {
    content = content.replace(ENTITY_AMPERSAND, '&#38;');
  }
  if (colored) {
    // Protect literal tag names before adding the wrapper itself.
    content = content.replace(
      /<\/?(?:span|mark)\b/gi,
      (tag) => `&#60;${tag.slice(1)}`
    );
  }
  if (colored || highlighted) {
    content = content.replaceAll('==', '&#61;&#61;');
    if (highlighted && !external && !colored && styledCodeBoundary) {
      // An equals sign at the edge is indistinguishable from a == delimiter.
      content = content.replace(/^=|=$/g, '&#61;');
    }
  }
  if (styledCodeBoundary) {
    content = protectCodeBoundary(content, node, tags);
  }

  const view = textExportView(node, content, previousIsCode, nextIsCode);
  const markdown = exportFormat(view, content);
  return wrapInsideMarkdownTags(
    markdown,
    tags,
    colored || highlighted || styledCodeBoundary
  );
}

export function wrapTextWithHtmlFormats(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  return (
    exportNativeText(node, external, exportFormat) ??
    exportFormat(node, node.getTextContent())
  );
}

function createHtmlTextFormatExporter(external: boolean): TextMatchTransformer {
  return {
    dependencies: [],
    export: (node, _exportChildren, exportFormat) => {
      if ($isLineBreakNode(node)) {
        const previous = node.getPreviousSibling();
        if (
          $isTextNode(previous) &&
          /(?:\\| {2,})$/.test($readExportText(previous)) &&
          !node.exportJSON().$?.mdHardLineBreak &&
          ($isInlineCode(previous) ||
            $hasStyledCodeOnLine(node, true) ||
            $hasStyledCodeOnLine(node, false))
        ) {
          // Lexical looks for a hard-break marker after inline text has
          // already been decoded. Supply a separate marker to keep that text.
          return '  \n';
        }
      }
      return $isTextNode(node) && !node.hasFormat('code')
        ? exportNativeText(node, external, exportFormat)
        : null;
    },
    regExp: /$a/,
    type: 'text-match',
  };
}

export const HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(false),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  HIGHLIGHT_MARK_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];

export const EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(true),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(
    MARK_FORMAT,
    /<mark(?: data-highlight="true")?>([^\r\n]*?)<\/mark>/i
  ),
  LITERAL_ENTITY_IMPORTER,
];
