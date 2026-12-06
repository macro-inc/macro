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

function wrapInsideMarkdownTags(
  content: string,
  formats: readonly HtmlTagPair[]
): string {
  if (formats.length === 0) return content;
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

const COLOR_SPAN_OPEN = /<span((?:[ \t]+data-(?:color|highlight)="[^"\n]*")+)>/;
const COLOR_SPAN = new RegExp(`${COLOR_SPAN_OPEN.source}(.*?)</span>`, 'i');

const COLOR_SPAN_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: COLOR_SPAN,
  regExp: COLOR_SPAN,
  replace: (node, [, attributes, content]) => {
    const color = attributes.match(/\sdata-color="([^"]*)"/i)?.[1];
    const highlight = attributes.match(/\sdata-highlight="([^"]*)"/i)?.[1];
    const styles = [];

    if (isTextColorToken(color)) {
      styles.push(`${TEXT_COLOR_PROPERTY}: ${textColorStyleValue(color)};`);
    }
    if (isHighlightColorToken(highlight)) {
      if (!node.hasFormat('highlight')) node.toggleFormat('highlight');
      const background = highlightColorStyleValue(highlight);
      if (background)
        styles.push(`${HIGHLIGHT_COLOR_PROPERTY}: ${background};`);
    }

    node.setTextContent(content);
    if (styles.length > 0) node.setStyle(styles.join(''));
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
const HTML_CODE_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: HTML_CODE,
  regExp: HTML_CODE,
  replace: (node, [, formats, content]) => {
    const storedFormats = new Set(formats?.split(' '));
    for (const { format, openTag, closeTag } of CODE_EMPHASIS) {
      if (content.startsWith(openTag) && content.endsWith(closeTag)) {
        content = content.slice(openTag.length, -closeTag.length);
        storedFormats.add(format);
      }
    }
    const code = content.replace(
      /&#(\d{1,7});|&[a-z]+;/gi,
      (entity, digits) => {
        const point = Number(digits);
        if (point <= 0x10ffff) return String.fromCodePoint(point);
        return HTML_ENTITIES[entity.toLowerCase()] ?? entity;
      }
    );
    // The imported code is literal. Replacing the matched node keeps the
    // enclosing Markdown parser from unescaping its contents again.
    const codeNode = $createTextNode(code)
      .setFormat(node.getFormat())
      .setStyle(node.getStyle())
      .toggleFormat('code');
    for (const { format } of CODE_EMPHASIS) {
      if (storedFormats.has(format) && !codeNode.hasFormat(format)) {
        codeNode.toggleFormat(format);
      }
    }
    node.replace(codeNode);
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
  markedHighlight: boolean
) {
  const formats = HTML_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  const { color, highlight } = readTextStyleColors(node);
  const tags: HtmlTagPair[] = [...formats];

  if (external) {
    if (highlight) tags.push(MARK_FORMAT);
  } else {
    const colorAttribute = color ? ` data-color="${color}"` : '';
    const highlightAttribute =
      highlight && (markedHighlight || highlight !== DEFAULT_HIGHLIGHT_COLOR)
        ? ` data-highlight="${highlight}"`
        : '';
    if (colorAttribute || highlightAttribute) {
      tags.push({
        openTag: `<span${colorAttribute}${highlightAttribute}>`,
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

function hasMixedHighlightRun(node: TextNode): boolean {
  if (!node.hasFormat('highlight')) return false;
  const code = node.hasFormat('code');
  for (const direction of ['getPreviousSibling', 'getNextSibling'] as const) {
    let sibling = node[direction]();
    while ($isTextNode(sibling) && sibling.hasFormat('highlight')) {
      if (sibling.hasFormat('code') !== code) return true;
      sibling = sibling[direction]();
    }
  }
  return false;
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

function markdownFormatNode(
  node: TextNode,
  markedCode: boolean,
  markedHighlight: boolean
): TextNode {
  // The native formatter's delimiter stack still sees code boundaries when
  // code is emitted separately. Use HTML for every part of a mixed highlight.
  const source = markedHighlight
    ? hideMarkdownFormats(node, (format) => format === 'highlight')
    : node;
  if (!CODE_EMPHASIS.some(({ format }) => node.hasFormat(format)))
    return source;
  if (markedCode) return hideCodeEmphasis(source);

  // The native formatter shares emphasis with adjacent text nodes. Give it
  // a read-only view of each boundary so it closes emphasis before marked
  // code and resumes it afterwards. The marked span owns its own emphasis.
  function formatSibling(sibling: LexicalNode | null) {
    return $isTextNode(sibling) &&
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
  mixedHighlight: boolean,
  serialize: (text: string) => string
): string {
  const text = node.getTextContent();
  if (node === formatNode && !mixedHighlight) return serialize(text);

  // Keep whitespace inside the new emphasis delimiters and highlight tags.
  const leading =
    mixedHighlight ||
    node.getPreviousSibling() !== formatNode.getPreviousSibling();
  const trailing =
    mixedHighlight || node.getNextSibling() !== formatNode.getNextSibling();
  const spaces = new Map<string, string>();
  const markedText = text.replace(
    /^[ \t]+|[ \t]+$/g,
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

function wrapInlineCode(
  node: TextNode,
  content: string,
  tags: readonly HtmlTagPair[],
  htmlCode: boolean
) {
  if (!htmlCode) return wrapWithHtmlTags(`\`${content}\``, tags, true);

  // Inline HTML still permits Markdown punctuation in its text. Encode it
  // along with HTML metacharacters so both parsers see a single code span.
  const code = content.replace(
    /[!-\/:-@[-`{-~\r\n]/g,
    (character) => `&#${character.charCodeAt(0)};`
  );
  const formats = CODE_EMPHASIS.filter(({ format }) => node.hasFormat(format));
  const formattedCode = wrapWithHtmlTags(code, formats, true);
  return wrapWithHtmlTags(
    `<code ${HTML_CODE_ATTRIBUTES}>${formattedCode}</code>`,
    tags,
    true
  );
}

function exportStyledInlineCode(
  node: TextNode,
  tags: readonly HtmlTagPair[],
  external: boolean,
  markedHighlight: boolean,
  exportFormat: ExportTextFormat
): string {
  const content = node.getTextContent();
  const htmlCode = needsMarkedCode(node);

  // Preserve the formatter's other delimiters while replacing its shared
  // backticks with a complete code span for each segment of this run.
  const placeholder = '\uFDD0';
  const markdown = exportFormat(
    markdownFormatNode(node, htmlCode, markedHighlight),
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
    !external &&
    !markedHighlight &&
    node.hasFormat('highlight') &&
    /^\s+$/.test(content);
  return highlight
    ? `${prefix}==${wrappedCode}==${suffix}`
    : `${prefix}${wrappedCode}${suffix}`;
}

function exportWithHtmlTags(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
) {
  const mixedHighlight = hasMixedHighlightRun(node);
  const markedHighlight = !external && mixedHighlight;
  const tags = getHtmlTags(node, external, markedHighlight);
  if (node.hasFormat('code') && isStyledCodeRun(node)) {
    return exportStyledInlineCode(
      node,
      tags,
      external,
      markedHighlight,
      exportFormat
    );
  }
  const formatNode = markdownFormatNode(node, false, markedHighlight);
  if (
    formatNode === node &&
    tags.length === 0 &&
    !node.hasFormat('highlight')
  ) {
    return null;
  }

  return exportWithBoundaryWhitespace(
    node,
    formatNode,
    mixedHighlight,
    (text) => {
      const markdown = exportFormat(formatNode, text);
      if (tags.length === 0 && node.hasFormat('highlight')) {
        return markdown.replace(ENTITY_AMPERSAND, '&#38;');
      }
      return wrapInsideMarkdownTags(markdown, tags);
    }
  );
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
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  HIGHLIGHT_MARK_IMPORTER,
  HTML_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];

export const EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(true),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(
    MARK_FORMAT,
    /<mark(?: data-highlight="true")?>(.*?)<\/mark>/i
  ),
  HTML_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];
