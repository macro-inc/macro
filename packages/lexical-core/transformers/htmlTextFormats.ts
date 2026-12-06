import {
  TEXT_FORMAT_TRANSFORMERS,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $createLineBreakNode,
  $createTextNode,
  $isLineBreakNode,
  $isTabNode,
  $isTextNode,
  type LexicalNode,
  type TextFormatType,
  type TextNode,
} from 'lexical';
import { $isUnlinkedTextNode } from '../nodes/UnlinkedTextNode';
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
import { HTML_ENTITIES } from '../utils/html-entities';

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
  formats: readonly HtmlTagPair[]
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
    const tag = MARKDOWN_TEXT_TAGS.find((candidate) =>
      inner.endsWith(candidate)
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
  // A literal closing tag in the text must not end its own wrapper.
  if (wrapsColor(formats)) {
    inner = inner.replace(ENTITY_AMPERSAND, '&#38;');
    inner = inner.replace(
      /<\/?(?:span|mark)\b/gi,
      (tag) => `&#60;${tag.slice(1)}`
    );
    inner = inner.replaceAll('==', '&#61;&#61;');
  }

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

const HTML_CODE_ATTRIBUTES = 'data-md-code="true"';
const HTML_CODE = new RegExp(
  `<code ${HTML_CODE_ATTRIBUTES}(?: data-md-format="([a-z ]+)")?>([^\\r\\n]*?)</code>`,
  'i'
);
const LITERAL_TEXT_FORMATS: HtmlTextFormat[] = [
  { format: 'bold', openTag: '<strong>', closeTag: '</strong>' },
  { format: 'italic', openTag: '<em>', closeTag: '</em>' },
  { format: 'strikethrough', openTag: '<del>', closeTag: '</del>' },
  ...HTML_TEXT_FORMATS,
];

function $createLiteralText(
  node: TextNode,
  content: string,
  tags: readonly HtmlTextFormat[],
  storedFormats = new Set<string>()
): TextNode {
  for (const { format, openTag, closeTag } of tags) {
    if (content.startsWith(openTag) && content.endsWith(closeTag)) {
      content = content.slice(openTag.length, -closeTag.length);
      storedFormats.add(format);
    }
  }
  const text = content.replace(/&#(\d{1,7});|&[a-z]+;/gi, (entity, digits) => {
    const point = Number(digits);
    if (point <= 0x10ffff) return String.fromCodePoint(point);
    return HTML_ENTITIES[entity.toLowerCase()] ?? entity;
  });
  const literal = $createTextNode(text)
    .setFormat(node.getFormat())
    .setStyle(node.getStyle());
  for (const { format } of tags) {
    if (storedFormats.has(format) && !literal.hasFormat(format)) {
      literal.toggleFormat(format);
    }
  }
  return literal;
}

const HTML_CODE_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: HTML_CODE,
  regExp: HTML_CODE,
  replace: (node, [, formats, content]) => {
    // The imported code is literal. Replacing the matched node keeps the
    // enclosing Markdown parser from unescaping its contents again.
    const codeNode = $createLiteralText(
      node,
      content,
      LITERAL_TEXT_FORMATS,
      new Set<string>(formats?.split(' '))
    ).toggleFormat('code');
    node.replace(codeNode);
  },
  type: 'text-match',
};

const LITERAL_TEXT_ATTRIBUTE = 'data-md-text="true"';
const LITERAL_TEXT_SPAN = new RegExp(
  `<span${COLOR_ATTRIBUTES.source}? ${LITERAL_TEXT_ATTRIBUTE}>([^\\r\\n]*?)</span>`,
  'i'
);
const LITERAL_HIGHLIGHT_MARK = new RegExp(
  `<mark (data-highlight="true") ${LITERAL_TEXT_ATTRIBUTE}>([^\\r\\n]*?)</mark>`,
  'i'
);
const LITERAL_TEXT_IMPORTERS: TextMatchTransformer[] = [
  LITERAL_TEXT_SPAN,
  LITERAL_HIGHLIGHT_MARK,
].map((regExp) => ({
  dependencies: [],
  importRegExp: regExp,
  regExp,
  replace: (node, [, attributes, content]) => {
    const literal = $createLiteralText(node, content, LITERAL_TEXT_FORMATS);
    if (regExp === LITERAL_HIGHLIGHT_MARK) {
      if (!literal.hasFormat('highlight')) literal.toggleFormat('highlight');
    } else {
      applyStoredColors(literal, attributes ?? '');
    }
    node.replace(literal);
  },
  type: 'text-match',
}));

const LITERAL_LINE_BREAK = '<br data-md-break="true">';
const literalLineBreakRegExp = new RegExp(LITERAL_LINE_BREAK, 'i');
const LITERAL_LINE_BREAK_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: literalLineBreakRegExp,
  regExp: literalLineBreakRegExp,
  replace: (node) => {
    node.replace($createLineBreakNode());
  },
  type: 'text-match',
};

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

// Attribute assignments contain single equals signs that can interrupt
// Lexical's delimiter scan for a surrounding ==highlight== run.
// A highlight opener may follow escaped pairs of backslashes.
const HIGHLIGHT_RUN = new RegExp(
  String.raw`(?<!=)(?<=(?<!\\)(?:\\\\)*)==(?=\S)((?:${COLOR_SPAN_OPEN.source}|\\.|=(?!=)|[^<=\\\n]|(?!${COLOR_SPAN_OPEN.source})<)+?)(?<!\s)==(?![=])`,
  'i'
);

// Mask inline code with the same boundaries Lexical uses for its backtick
// format. Matching on the mask preserves source offsets and ignores == in code.
const INLINE_CODE_SPAN = /(^|[^\\`])(`(?:\\`|[^`])+?`)(?!`)/g;

class HighlightRunRegExp extends RegExp {
  override exec(source: string): RegExpExecArray | null {
    if (!source.includes('==')) return null;
    const masked = source.replace(
      INLINE_CODE_SPAN,
      (_, prefix: string, code: string) => prefix + 'x'.repeat(code.length)
    );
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

export function needsLiteralCode(node: TextNode): boolean {
  return (
    node.hasFormat('code') &&
    (hasStoredTextColors(node) ||
      LITERAL_TEXT_FORMATS.some(({ format }) => node.hasFormat(format)))
  );
}

function isTextRunMember(node: LexicalNode | null): node is TextNode {
  // Tabs and explicitly unlinked URLs have their own Markdown behavior.
  return $isTextNode(node) && !$isTabNode(node) && !$isUnlinkedTextNode(node);
}

function needsLiteralRun(first: TextNode): boolean {
  let node: LexicalNode | null = first;
  while (isTextRunMember(node)) {
    if (needsLiteralCode(node)) return true;
    node = node.getNextSibling();
  }
  return false;
}

function encodeLiteralText(content: string): string {
  // Character references protect punctuation and line separators from the
  // Markdown parser. Encode ampersands too so decoding once preserves a
  // typed entity spelling.
  return content.replace(
    /[!-\/:-@[-`{-~\r\n\u2028\u2029]/g,
    (character) => `&#${character.charCodeAt(0)};`
  );
}

function getLiteralText(
  node: TextNode,
  exportFormat: ExportTextFormat
): string {
  const content = node.getTextContent();
  const sentinel = '\uFDD0';
  const placeholder = content.includes(sentinel)
    ? sentinel.repeat(content.length + 1)
    : sentinel;

  // Selection export substitutes its slice for the supplied text. Use an
  // isolated code view to read that slice without escaping or sharing tags.
  const literalView = new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'hasFormat') {
        return (format: TextFormatType) => format === 'code';
      }
      if (key === 'getPreviousSibling' || key === 'getNextSibling') {
        return () => null;
      }
      return Reflect.get(target, key, receiver);
    },
  });
  const rendered = exportFormat(literalView, placeholder);
  if (rendered === placeholder || rendered === `\`${placeholder}\``) {
    return content;
  }
  const firstTick = rendered.indexOf('`');
  const lastTick = rendered.lastIndexOf('`');
  if (firstTick === lastTick) return rendered;
  return (
    rendered.slice(0, firstTick) +
    rendered.slice(firstTick + 1, lastTick) +
    rendered.slice(lastTick + 1)
  );
}

function exportLiteralText(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  const text = getLiteralText(node, exportFormat);
  if (!text) return '';

  const formats = LITERAL_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  const content = wrapWithHtmlTags(encodeLiteralText(text), formats);
  const { color, highlight } = readTextStyleColors(node);
  const attributes = external
    ? ''
    : storedColorAttributes({ color, highlight });
  if (node.hasFormat('code')) {
    const code = `<code ${HTML_CODE_ATTRIBUTES}>${content}</code>`;
    if (external && highlight) {
      return `${MARK_FORMAT.openTag}${code}${MARK_FORMAT.closeTag}`;
    }
    return attributes ? `<span${attributes}>${code}</span>` : code;
  }

  if (external && highlight) {
    return `<mark data-highlight="true" ${LITERAL_TEXT_ATTRIBUTE}>${content}</mark>`;
  }
  return `<span${attributes} ${LITERAL_TEXT_ATTRIBUTE}>${content}</span>`;
}

function exportNativeText(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string | null {
  const tags = getHtmlTags(node, external);
  if (tags.length === 0 && !node.hasFormat('highlight')) return null;

  const markdown = exportFormat(node, node.getTextContent());
  return tags.length === 0
    ? markdown.replace(ENTITY_AMPERSAND, '&#38;')
    : wrapInsideMarkdownTags(markdown, tags);
}

export function wrapTextWithHtmlFormats(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  if (needsLiteralCode(node)) {
    return exportLiteralText(node, external, exportFormat);
  }
  return (
    exportNativeText(node, external, exportFormat) ??
    exportFormat(node, node.getTextContent())
  );
}

/** Serializes each sibling text run in one representation. */
function createHtmlTextFormatExporter(external: boolean): TextMatchTransformer {
  let nextSibling: LexicalNode | null = null;
  let literalRun = false;
  return {
    dependencies: [],
    export: (node, _exportChildren, exportFormat) => {
      if (!isTextRunMember(node)) {
        const followsLiteralRun = node === nextSibling && literalRun;
        nextSibling = null;
        // An explicit break keeps Lexical from treating the decoded backslash
        // or spaces at the end of the run as a hard-break marker.
        if (followsLiteralRun && $isLineBreakNode(node)) {
          return LITERAL_LINE_BREAK;
        }
        return $isTextNode(node)
          ? exportNativeText(node, external, exportFormat)
          : null;
      }

      // Lexical visits each parent's children in order, including on selection
      // export. Reuse the decision only for the immediate successor. The first
      // node of a run is always scanned again in a new traversal.
      if (node !== nextSibling) literalRun = needsLiteralRun(node);
      nextSibling = node.getNextSibling();
      return literalRun
        ? exportLiteralText(node, external, exportFormat)
        : exportNativeText(node, external, exportFormat);
    },
    regExp: /$a/,
    type: 'text-match',
  };
}

export const HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(false),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  ...LITERAL_TEXT_IMPORTERS,
  LITERAL_LINE_BREAK_IMPORTER,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  HIGHLIGHT_MARK_IMPORTER,
  HTML_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];

export const EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(true),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  ...LITERAL_TEXT_IMPORTERS,
  LITERAL_LINE_BREAK_IMPORTER,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(
    MARK_FORMAT,
    /<mark(?: data-highlight="true")?>([^\r\n]*?)<\/mark>/i
  ),
  HTML_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];
