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
  $dropsCodeStyle,
  $isInlineCode,
  $isolateStyledTextAtCodeBoundary,
  codeFormatView,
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

const HTML_EMPHASIS: HtmlTextFormat[] = [
  { closeTag: '</strong>', format: 'bold', openTag: '<strong>' },
  { closeTag: '</em>', format: 'italic', openTag: '<em>' },
  { closeTag: '</s>', format: 'strikethrough', openTag: '<s>' },
];

const ALTERNATE_EMPHASIS: HtmlTextFormat[] = [
  { closeTag: '__', format: 'bold', openTag: '__' },
  { closeTag: '_', format: 'italic', openTag: '_' },
  { closeTag: '~~', format: 'strikethrough', openTag: '~~' },
];

function readWrappedEmphasis(node: TextNode, content: string): string {
  const highlighted = content.startsWith('==') && content.endsWith('==');
  let inner = highlighted ? content.slice(2, -2) : content;
  let found = false;
  for (const { format, openTag, closeTag } of HTML_EMPHASIS) {
    if (!inner.startsWith(openTag) || !inner.endsWith(closeTag)) continue;
    if (!node.hasFormat(format)) node.toggleFormat(format);
    inner = inner.slice(openTag.length, -closeTag.length);
    found = true;
  }
  if (!found) return content;
  if (highlighted && !node.hasFormat('highlight'))
    node.toggleFormat('highlight');
  return inner;
}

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
      textNode.setTextContent(
        match[0].toLowerCase().startsWith('<mark data-highlight="true">')
          ? readWrappedEmphasis(textNode, match[1])
          : match[1]
      );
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
    node.setTextContent(readWrappedEmphasis(node, content));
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
    if (
      $isTextNode(sibling) &&
      $isInlineCode(sibling) &&
      $dropsCodeStyle(sibling)
    ) {
      return true;
    }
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
    if ($isTextNode(node) && $dropsCodeStyle(node)) return true;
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
  nextIsCode: boolean,
  wrapHighlight: boolean,
  isolate: boolean
): TextNode {
  return new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'hasFormat' && (wrapHighlight || isolate)) {
        return (format: TextFormatType) =>
          format !== 'highlight' &&
          (!isolate || !HTML_EMPHASIS.some((tag) => tag.format === format)) &&
          node.hasFormat(format);
      }
      if (key === 'getPreviousSibling') {
        const previous = node.getPreviousSibling();
        if (isolate || $isolateStyledTextAtCodeBoundary(previous))
          return () => null;
        if (previousIsCode) return () => codeFormatView(previous);
      }
      if (key === 'getNextSibling') {
        const next = node.getNextSibling();
        if (isolate || $isolateStyledTextAtCodeBoundary(next))
          return () => null;
        if (nextIsCode) return () => codeFormatView(next);
      }
      // The selected text has already been sliced, before encoding entities.
      if (key === 'isSelected') return () => false;
      if (key === 'getTextContent') return () => content;
      return Reflect.get(target, key, receiver);
    },
  });
}

function protectTextPayload(
  raw: string,
  node: TextNode,
  tags: HtmlTagPair[],
  {
    colored,
    external,
    highlighted,
    styledCodeBoundary,
  }: {
    colored: boolean;
    external: boolean;
    highlighted: boolean;
    styledCodeBoundary: boolean;
  }
): string {
  let content = raw;
  if (colored || highlighted || styledCodeBoundary) {
    content = content.replace(ENTITY_AMPERSAND, '&#38;');
  }
  if (colored) {
    // Protect literal tag names before adding the wrapper itself.
    content = content.replace(
      /<\/?(?:span|mark|strong|em|s)\b/gi,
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

  return content;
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
  const isolate = $isolateStyledTextAtCodeBoundary(node);
  if (
    tags.length === 0 &&
    !highlighted &&
    !touchesCode &&
    !isolate &&
    !$isolateStyledTextAtCodeBoundary(previous) &&
    !$isolateStyledTextAtCodeBoundary(next)
  )
    return null;

  const styledCodeBoundary =
    $hasStyledCodeAtBoundary(previous, true) ||
    $hasStyledCodeAtBoundary(next, false) ||
    (touchesCode && (colored || highlighted)) ||
    isolate;
  const raw = $readExportText(node);
  if (!raw) return '';
  // When a highlight's payload is wrapped or starts with a character
  // reference, split bold/italic delimiters can flank it differently than text.
  // Keep native emphasis together and place the highlight inside it.
  const wrapHighlight =
    !external &&
    touchesCode &&
    highlighted &&
    node.hasFormat('bold') &&
    node.hasFormat('italic') &&
    (colored || /^\s|\s$/.test(raw));
  const content = protectTextPayload(raw, node, tags, {
    colored,
    external,
    highlighted,
    styledCodeBoundary,
  });

  const view = textExportView(
    node,
    content,
    previousIsCode,
    nextIsCode,
    wrapHighlight || isolate,
    isolate
  );
  const markdown = exportFormat(view, content);
  if (isolate) {
    const formats = colored ? HTML_EMPHASIS : ALTERNATE_EMPHASIS;
    const emphasis = formats.filter(({ format }) => node.hasFormat(format));
    const wrapped = wrapWithHtmlTags(markdown, emphasis);
    return wrapWithHtmlTags(
      !external && highlighted ? `==${wrapped}==` : wrapped,
      tags
    );
  }
  return wrapInsideMarkdownTags(
    markdown,
    wrapHighlight ? [{ openTag: '==', closeTag: '==' }, ...tags] : tags,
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
