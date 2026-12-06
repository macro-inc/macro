import {
  TEXT_FORMAT_TRANSFORMERS,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $createTextNode,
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
  formats: readonly HtmlTagPair[],
  inlineCode = false
): string {
  // A literal closing tag in the text must not end its own wrapper.
  if (wrapsColor(formats)) {
    if (!inlineCode) inner = inner.replace(ENTITY_AMPERSAND, '&#38;');
    inner = inner.replace(
      /<\/?(?:span|mark)\b/gi,
      (tag) => `&#60;${tag.slice(1)}`
    );
    if (!inlineCode) inner = inner.replaceAll('==', '&#61;&#61;');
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
  regExp = new RegExp(`${openTag}(.*?)${closeTag}`, 'i')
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
const COLOR_SPAN = new RegExp(`${COLOR_SPAN_OPEN.source}(.*?)</span>`, 'i');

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
  `<code ${HTML_CODE_ATTRIBUTES}(?: data-md-format="([a-z ]+)")?>(.*?)</code>`,
  'i'
);
const CODE_EMPHASIS: HtmlTextFormat[] = [
  { format: 'bold', openTag: '<strong>', closeTag: '</strong>' },
  { format: 'italic', openTag: '<em>', closeTag: '</em>' },
  { format: 'strikethrough', openTag: '<del>', closeTag: '</del>' },
];
const LITERAL_TEXT_FORMATS = [...CODE_EMPHASIS, ...HTML_TEXT_FORMATS];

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
      CODE_EMPHASIS,
      new Set<string>(formats?.split(' '))
    ).toggleFormat('code');
    node.replace(codeNode);
  },
  type: 'text-match',
};

const LITERAL_TEXT_ATTRIBUTE = 'data-md-text="true"';
const LITERAL_COLOR_SPAN = new RegExp(
  `<span${COLOR_ATTRIBUTES.source} ${LITERAL_TEXT_ATTRIBUTE}>(.*?)</span>`,
  'i'
);
const LITERAL_HIGHLIGHT_MARK = new RegExp(
  `<mark (data-highlight="true") ${LITERAL_TEXT_ATTRIBUTE}>(.*?)</mark>`,
  'i'
);
const LITERAL_TEXT_IMPORTERS: TextMatchTransformer[] = [
  LITERAL_COLOR_SPAN,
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
      applyStoredColors(literal, attributes);
    }
    node.replace(literal);
  },
  type: 'text-match',
}));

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

export function wrapTextWithHtmlFormats(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  return (
    exportWithHtmlTags(node, external, exportFormat) ??
    exportFormat(node, node.getTextContent())
  );
}

function getHtmlTags(
  node: TextNode,
  external: boolean,
  codeBoundary?: 'code' | 'text'
) {
  const { color, highlight } = readTextStyleColors(node);
  const tags: HtmlTagPair[] =
    codeBoundary === 'text'
      ? []
      : HTML_TEXT_FORMATS.filter(({ format }) => node.hasFormat(format));
  const literalText =
    codeBoundary === 'text' ? ` ${LITERAL_TEXT_ATTRIBUTE}` : '';

  if (external) {
    if (highlight) {
      tags.push({
        openTag: `<mark data-highlight="true"${literalText}>`,
        closeTag: MARK_FORMAT.closeTag,
      });
    }
  } else {
    const colorAttribute = color ? ` data-color="${color}"` : '';
    const highlightAttribute =
      highlight && (codeBoundary || highlight !== DEFAULT_HIGHLIGHT_COLOR)
        ? ` data-highlight="${highlight}"`
        : '';
    if (colorAttribute || highlightAttribute) {
      tags.push({
        openTag: `<span${colorAttribute}${highlightAttribute}${literalText}>`,
        closeTag: '</span>',
      });
    }
  }

  return tags;
}

function isStyledCodeRun(node: TextNode): boolean {
  if (node.hasFormat('highlight') || hasStoredTextColors(node)) return true;
  for (const direction of ['getPreviousSibling', 'getNextSibling'] as const) {
    let sibling = node[direction]();
    while ($isTextNode(sibling) && sibling.hasFormat('code')) {
      if (sibling.hasFormat('highlight') || hasStoredTextColors(sibling)) {
        return true;
      }
      sibling = sibling[direction]();
    }
  }
  return false;
}

function hasHighlightAcrossCodeBoundary(node: TextNode): boolean {
  if (!node.hasFormat('highlight')) return false;
  const code = node.hasFormat('code');
  // Only the two segments at the transition need explicit wrappers. The
  // rest of a contiguous highlight can use native Markdown independently.
  return [node.getPreviousSibling(), node.getNextSibling()].some(
    (sibling) =>
      $isTextNode(sibling) &&
      sibling.hasFormat('highlight') &&
      sibling.hasFormat('code') !== code
  );
}

function needsMarkedCode(node: TextNode): boolean {
  const previous = node.getPreviousSibling();
  const next = node.getNextSibling();
  return (
    ($isTextNode(previous) && previous.hasFormat('code')) ||
    ($isTextNode(next) && next.hasFormat('code')) ||
    /[\\`&<>|\r\n]|^\s|\s$/.test(node.getTextContent())
  );
}

function hideMarkdownFormats(
  node: TextNode,
  hide: (format: TextFormatType) => boolean
): TextNode {
  return new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'hasFormat') {
        return (format: TextFormatType) =>
          !hide(format) && target.hasFormat(format);
      }
      return Reflect.get(target, key, receiver);
    },
  });
}

function hideCodeEmphasis(node: TextNode): TextNode {
  return hideMarkdownFormats(node, (format) =>
    CODE_EMPHASIS.some((entry) => entry.format === format)
  );
}

function markdownFormatNode(node: TextNode, markedCode: boolean): TextNode {
  const source = markedCode ? hideCodeEmphasis(node) : node;
  const sharesEmphasis =
    !markedCode && CODE_EMPHASIS.some(({ format }) => node.hasFormat(format));
  // The native formatter shares emphasis with adjacent text nodes. Give it
  // a read-only view of each boundary so it closes emphasis before marked
  // code and resumes it afterwards. The marked span owns its own emphasis.
  function formatSibling(sibling: LexicalNode | null) {
    if (!$isTextNode(sibling)) return sibling;
    if (hasHighlightAcrossCodeBoundary(sibling)) {
      return hideMarkdownFormats(sibling, () => true);
    }
    return sharesEmphasis &&
      sibling.hasFormat('code') &&
      CODE_EMPHASIS.some(
        ({ format }) => node.hasFormat(format) && sibling.hasFormat(format)
      ) &&
      needsMarkedCode(sibling) &&
      isStyledCodeRun(sibling)
      ? hideCodeEmphasis(sibling)
      : sibling;
  }

  const previous = node.getPreviousSibling();
  const next = node.getNextSibling();
  const formatPrevious = formatSibling(previous);
  const formatNext = formatSibling(next);
  if (formatPrevious === previous && formatNext === next) return source;
  return new Proxy(source, {
    get(target, key, receiver) {
      if (key === 'getPreviousSibling') return () => formatPrevious;
      if (key === 'getNextSibling') return () => formatNext;
      return Reflect.get(target, key, receiver);
    },
  });
}

function exportWithBoundaryWhitespace(
  node: TextNode,
  formatNode: TextNode,
  serialize: (text: string) => string
): string {
  const text = node.getTextContent();
  if (node === formatNode) return serialize(text);

  // Keep whitespace inside emphasis when it closes at marked inline code.
  const leading = node.getPreviousSibling() !== formatNode.getPreviousSibling();
  const trailing = node.getNextSibling() !== formatNode.getNextSibling();
  const spaces = new Map<string, string>();
  const markedText = text.replace(
    new RegExp(
      `${LEADING_WHITESPACE.source}|${TRAILING_WHITESPACE.source}`,
      'g'
    ),
    (space, index: number) => {
      if (
        !(index === 0 && leading) &&
        !(index + space.length === text.length && trailing)
      ) {
        return space;
      }
      // Keep generated entities out of the literal-entity escape pass.
      let marker = `\uFDD1${index}\uFDD2`;
      while (text.includes(marker)) marker += '\uFDD2';
      spaces.set(
        marker,
        space.replace(/./g, (character) => `&#${character.charCodeAt(0)};`)
      );
      return marker;
    }
  );
  let markdown = serialize(markedText);
  for (const [marker, entity] of spaces) {
    markdown = markdown.replace(marker, entity);
  }
  return markdown;
}

function encodeLiteralText(content: string): string {
  // Character references keep the parser from reading literal punctuation
  // as Markdown or HTML. An ampersand in the source is encoded like any
  // other character, so a typed entity spelling survives a single decode.
  return content.replace(
    /[!-\/:-@[-`{-~\r\n]/g,
    (character) => `&#${character.charCodeAt(0)};`
  );
}

function wrapInlineCode(
  node: TextNode,
  content: string,
  tags: readonly HtmlTagPair[],
  htmlCode: boolean
) {
  if (!htmlCode) return wrapWithHtmlTags(`\`${content}\``, tags, true);

  const formats = CODE_EMPHASIS.filter(({ format }) => node.hasFormat(format));
  const formattedCode = wrapWithHtmlTags(
    encodeLiteralText(content),
    formats,
    true
  );
  return wrapWithHtmlTags(
    `<code ${HTML_CODE_ATTRIBUTES}>${formattedCode}</code>`,
    tags,
    true
  );
}

function exportHighlightAtCodeBoundary(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  const content = node.getTextContent();
  let placeholder = '\uFDD0';
  while (content.includes(placeholder)) placeholder += '\uFDD0';

  // Selection export substitutes its slice for the supplied text. Ask for
  // an isolated code span to get that slice without Markdown escaping.
  const literalView = new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'hasFormat')
        return (format: TextFormatType) => format === 'code';
      if (key === 'getPreviousSibling' || key === 'getNextSibling')
        return () => null;
      return Reflect.get(target, key, receiver);
    },
  });
  const rendered = exportFormat(literalView, placeholder);
  const firstTick = rendered.indexOf('`');
  const lastTick = rendered.lastIndexOf('`');
  const text =
    rendered === `\`${placeholder}\``
      ? content
      : rendered.slice(0, firstTick) +
        rendered.slice(firstTick + 1, lastTick) +
        rendered.slice(lastTick + 1);

  if (node.hasFormat('code')) {
    return wrapInlineCode(
      node,
      text,
      getHtmlTags(node, external, 'code'),
      true
    );
  }

  const formats = LITERAL_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  return wrapWithHtmlTags(
    wrapWithHtmlTags(encodeLiteralText(text), formats, true),
    getHtmlTags(node, external, 'text'),
    true
  );
}

function exportStyledInlineCode(
  node: TextNode,
  tags: readonly HtmlTagPair[],
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  const content = node.getTextContent();
  const htmlCode = needsMarkedCode(node);

  // Preserve the formatter's other delimiters while replacing its shared
  // backticks with a complete code span for each segment of this run.
  const placeholder = '\uFDD0';
  const markdown = exportFormat(
    markdownFormatNode(node, htmlCode),
    placeholder
  );
  // Selection export substitutes the selected text for the placeholder. Use
  // the contents of its code span so text outside the selection is never copied.
  if (!markdown.includes(placeholder)) {
    const slice = /^([^`]*)`(.*)`([^`]*)$/.exec(markdown);
    if (!slice) return markdown;
    return `${slice[1]}${wrapInlineCode(node, slice[2], tags, htmlCode)}${slice[3]}`;
  }
  const [before, after] = markdown.split(placeholder);
  const prefix = before.replaceAll('`', '');
  const suffix = after.replaceAll('`', '');
  const wrappedCode = wrapInlineCode(node, content, tags, htmlCode);
  // The formatter omits highlight delimiters for whitespace-only nodes.
  const highlight =
    !external && node.hasFormat('highlight') && /^\s+$/.test(content);
  return highlight
    ? `${prefix}==${wrappedCode}==${suffix}`
    : `${prefix}${wrappedCode}${suffix}`;
}

function exportWithHtmlTags(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
) {
  if (hasHighlightAcrossCodeBoundary(node)) {
    return exportHighlightAtCodeBoundary(node, external, exportFormat);
  }

  const tags = getHtmlTags(node, external);
  if (node.hasFormat('code') && isStyledCodeRun(node)) {
    return exportStyledInlineCode(node, tags, external, exportFormat);
  }
  const formatNode = markdownFormatNode(node, false);
  if (
    formatNode === node &&
    tags.length === 0 &&
    !node.hasFormat('highlight')
  ) {
    return null;
  }

  return exportWithBoundaryWhitespace(node, formatNode, (text) => {
    const markdown = exportFormat(formatNode, text);
    if (tags.length === 0 && node.hasFormat('highlight')) {
      return markdown.replace(ENTITY_AMPERSAND, '&#38;');
    }
    return wrapInsideMarkdownTags(markdown, tags);
  });
}

/**
 * Serializes Lexical formats whose Markdown representation uses paired HTML
 * tags. Lexical's text-format transformers only support symmetric delimiters,
 * so these formats must be handled as a text-match export instead.
 */
function createHtmlTextFormatExporter(external: boolean): TextMatchTransformer {
  return {
    dependencies: [],
    export: (node: LexicalNode, _exportChildren, exportFormat) => {
      if (!$isTextNode(node)) return null;
      return exportWithHtmlTags(node, external, exportFormat);
    },
    regExp: /$a/,
    type: 'text-match',
  };
}

export const HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(false),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  ...LITERAL_TEXT_IMPORTERS,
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
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(
    MARK_FORMAT,
    /<mark(?: data-highlight="true")?>(.*?)<\/mark>/i
  ),
  HTML_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];
