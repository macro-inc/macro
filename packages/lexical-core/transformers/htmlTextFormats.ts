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

const HTML_CODE_OPEN = '<code data-md-code="true">';
const HTML_CODE = new RegExp(`${HTML_CODE_OPEN}(.*?)</code>`, 'i');
const HTML_CODE_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: HTML_CODE,
  regExp: HTML_CODE,
  replace: (node, [, content]) => {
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
    node.replace(
      $createTextNode(code)
        .setFormat(node.getFormat())
        .setStyle(node.getStyle())
        .toggleFormat('code')
    );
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
const HIGHLIGHT_RUN = new RegExp(
  String.raw`(?<![=\\])==(?=\S)((?:${COLOR_SPAN_OPEN.source}|\\.|=(?!=)|[^<=\\\n]|(?!${COLOR_SPAN_OPEN.source})<)+?)(?<!\s)==(?![=])`,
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

function getHtmlTags(node: TextNode, external: boolean) {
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
      highlight && highlight !== DEFAULT_HIGHLIGHT_COLOR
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

function isStyledInlineCode(node: LexicalNode | null, external: boolean) {
  return (
    $isTextNode(node) &&
    node.hasFormat('code') &&
    (node.hasFormat('highlight') || wrapsColor(getHtmlTags(node, external)))
  );
}

function codeRunNeedsHtml(node: TextNode): boolean {
  if (!node.hasFormat('code')) return false;

  // Delimit each segment independently when a styled run contains text that
  // can change how its backticks or escapes are parsed.
  let styled = isStyledInlineCode(node, false);
  const unsafe = /[\\`&<>|\r\n]|^\s|\s$/;
  let needsEscape = unsafe.test(node.getTextContent());
  for (const direction of ['getPreviousSibling', 'getNextSibling'] as const) {
    let sibling = node[direction]();
    while ($isTextNode(sibling) && sibling.hasFormat('code')) {
      if (styled && needsEscape) return true;
      styled ||= isStyledInlineCode(sibling, false);
      needsEscape ||= unsafe.test(sibling.getTextContent());
      sibling = sibling[direction]();
    }
  }
  return styled && needsEscape;
}

function wrapInlineCode(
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
  return wrapWithHtmlTags(`${HTML_CODE_OPEN}${code}</code>`, tags, true);
}

function exportStyledInlineCode(
  node: TextNode,
  tags: readonly HtmlTagPair[],
  external: boolean,
  htmlCode: boolean,
  exportFormat: ExportTextFormat
): string {
  // Read delimiters from the formatter without letting literal code characters
  // look like Markdown boundaries. Lexical shares backticks across adjacent
  // code nodes, so stop and restart any unwrapped code runs at the HTML tags.
  const placeholder = '\uFDD0';
  const markdown = exportFormat(node, placeholder);
  // Selection export substitutes the selected text for the placeholder. Use
  // the contents of its code span so text outside the selection is never copied.
  if (!markdown.includes(placeholder)) {
    const slice = /^([^`]*)`(.*)`([^`]*)$/.exec(markdown);
    if (!slice) return markdown;
    return `${slice[1]}${wrapInlineCode(slice[2], tags, htmlCode)}${slice[3]}`;
  }
  const [before, after] = markdown.split(placeholder);
  const previous = node.getPreviousSibling();
  const next = node.getNextSibling();
  const prefix = before.endsWith('`') ? before.slice(0, -1) : before;
  const suffix = after.startsWith('`') ? after.slice(1) : after;
  const content = node.getTextContent();
  const wrappedCode = wrapInlineCode(content, tags, htmlCode);
  if (htmlCode) {
    // The formatter omits highlight delimiters for whitespace-only nodes.
    const highlight =
      !external && node.hasFormat('highlight') && /^\s+$/.test(content);
    return highlight
      ? `${prefix}==${wrappedCode}==${suffix}`
      : `${prefix}${wrappedCode}${suffix}`;
  }

  const closePrevious =
    prefix === before &&
    $isTextNode(previous) &&
    previous.hasFormat('code') &&
    !isStyledInlineCode(previous, external);
  const reopenNext =
    suffix === after &&
    $isTextNode(next) &&
    next.hasFormat('code') &&
    !isStyledInlineCode(next, external);
  return `${closePrevious ? '`' : ''}${prefix}${wrappedCode}${suffix}${reopenNext ? '`' : ''}`;
}

function exportWithHtmlTags(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
) {
  const tags = getHtmlTags(node, external);
  const htmlCode = codeRunNeedsHtml(node);
  if (htmlCode || isStyledInlineCode(node, external)) {
    return exportStyledInlineCode(node, tags, external, htmlCode, exportFormat);
  }
  if (tags.length === 0 && !node.hasFormat('highlight')) return null;

  const markdown = exportFormat(node, node.getTextContent());
  if (tags.length === 0 && node.hasFormat('highlight')) {
    return markdown.replace(ENTITY_AMPERSAND, '&#38;');
  }
  return wrapInsideMarkdownTags(markdown, tags);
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
