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
import { $readExportText } from './markdownExportSelection';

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

const STYLED_TEXT_FORMATS: HtmlTextFormat[] = [
  { closeTag: '</strong>', format: 'bold', openTag: '<strong>' },
  { closeTag: '</em>', format: 'italic', openTag: '<em>' },
  { closeTag: '</s>', format: 'strikethrough', openTag: '<s>' },
  ...HTML_TEXT_FORMATS,
];

function readStyledText(node: TextNode, content: string): string {
  for (const { format, openTag, closeTag } of STYLED_TEXT_FORMATS) {
    if (!content.startsWith(openTag) || !content.endsWith(closeTag)) continue;
    if (!node.hasFormat(format)) node.toggleFormat(format);
    content = content.slice(openTag.length, -closeTag.length);
  }
  return content;
}

const MARKDOWN_TEXT_TAGS = [
  ...new Set(
    TEXT_FORMAT_TRANSFORMERS.filter(({ format }) => format.length === 1).map(
      ({ tag }) => tag
    )
  ),
].sort((left, right) => right.length - left.length);

type HtmlTagPair = Pick<HtmlTextFormat, 'openTag' | 'closeTag'>;
type ExportTextFormat = (node: TextNode, content: string) => string;

function wrapInsideMarkdownTags(
  content: string,
  formats: HtmlTagPair[],
  highlight = false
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
    const tag = MARKDOWN_TEXT_TAGS.find((candidate) =>
      inner.endsWith(candidate)
    );
    const boundary = whitespace ?? tag;
    if (!boundary) break;
    suffix = boundary + suffix;
    inner = inner.slice(0, -boundary.length);
  }

  if (highlight) {
    if (prefix.endsWith('==')) {
      // A native highlight just closed. Adjacent == delimiters are parsed as
      // one run, so let the span's attribute carry the highlight here.
      formats = formats.map((tag, index) =>
        index === 0 && !tag.openTag.includes(' data-highlight=')
          ? {
              ...tag,
              openTag: tag.openTag.slice(0, -1) + ' data-highlight="yellow">',
            }
          : tag
      );
    } else {
      formats = [{ openTag: '==', closeTag: '==' }, ...formats];
    }
  }

  const openingTags = formats.map(({ openTag }) => openTag).join('');
  const closingTags = formats
    .toReversed()
    .map(({ closeTag }) => closeTag)
    .join('');

  return `${prefix}${openingTags}${inner}${closingTags}${suffix}`;
}

// Match the same single-backtick spans as Lexical's inline-code importer.
const INLINE_CODE = /(^|[^\\\x60])\x60((?:\\\x60|[^\x60])+?)\x60(?!\x60)/g;

function endOutsideInlineCode(node: TextNode, match: RegExpMatchArray) {
  const start = match.index ?? 0;
  const end = start + match[0].length;
  for (const code of node.getTextContent().matchAll(INLINE_CODE)) {
    const codeStart = code.index + code[1].length;
    const codeEnd = code.index + code[0].length;
    if (start < codeEnd && end > codeStart) return false;
  }
  return end;
}

// A wrapper can leave its neighboring code at the start of a split text
// node. Lexical unescapes that node in place after matching the code. Hold
// the literal payload until the surrounding native formats have been applied.
const preservedCode = new WeakMap<LexicalNode, Map<string, string>>();
let nextCodeId = 0;
const PRESERVED_CODE = /!\uFDD0\d+\uFDD1!/;

function preserveAdjacentCode(wrapper: TextNode, match: RegExpMatchArray) {
  const start = match.index ?? 0;
  const input = match.input ?? '';
  // A literal lookalike could hide the generated match or impersonate it.
  if (/[\uFDD0\uFDD1]/.test(input)) return;
  const parent = wrapper.getParentOrThrow();
  const neighbors = [
    {
      node: wrapper.getPreviousSibling(),
      source: input.slice(0, start),
      before: true,
    },
    {
      node: wrapper.getNextSibling(),
      source: input.slice(start + match[0].length),
      before: false,
    },
  ];
  for (const { node, source, before } of neighbors) {
    // These are the as-yet unparsed siblings from Lexical's match split.
    if (!source || !$isTextNode(node) || node.getTextContent() !== source)
      continue;
    const spans = source.matchAll(INLINE_CODE);
    const span = before ? [...spans].at(-1) : spans.next().value;
    if (!span || !/\\[!-/:-@[-\x60{-~]|&#\d+;/.test(span[2])) continue;

    const codeStart = span.index + span[1].length;
    const codeEnd = span.index + span[0].length;
    const gap = before ? source.slice(codeEnd) : source.slice(0, codeStart);
    if (/[^\s*_~=]/.test(gap)) continue;

    let replacements = preservedCode.get(parent);
    if (!replacements) {
      replacements = new Map();
      preservedCode.set(parent, replacements);
    }
    // Punctuation at each edge behaves like a backtick for emphasis.
    const token = `!\uFDD0${nextCodeId++}\uFDD1!`;
    replacements.set(token, span[2]);
    node.setTextContent(
      source.slice(0, codeStart) + token + source.slice(codeEnd)
    );
  }
}

const PRESERVED_CODE_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  getEndIndex: (node, match) =>
    preservedCode.get(node.getParentOrThrow())?.has(match[0])
      ? (match.index ?? 0) + match[0].length
      : false,
  importRegExp: PRESERVED_CODE,
  regExp: PRESERVED_CODE,
  replace: (node, [token]) => {
    const replacements = preservedCode.get(node.getParentOrThrow());
    const content = replacements?.get(token);
    if (content === undefined) return node;
    replacements?.delete(token);
    // Use a new node so Lexical's final Markdown unescape applies to the
    // source node instead of collapsing backslashes in the code payload.
    node.replace(
      $createTextNode(content).setFormat(node.getFormat()).toggleFormat('code')
    );
  },
  type: 'text-match',
};

function createHtmlTextFormatImporter(
  { format, openTag }: HtmlTextFormat,
  pattern?: RegExp,
  styled = false
): TextMatchTransformer {
  const tag = openTag.slice(1, -1);
  const regExp = pattern ?? new RegExp(`<${tag}>(.*?)</${tag}>`, 'i');

  return {
    dependencies: [],
    ...(styled ? { getEndIndex: endOutsideInlineCode } : {}),
    importRegExp: regExp,
    regExp,
    replace: (textNode: TextNode, match: RegExpMatchArray) => {
      if (
        styled &&
        match[0].slice(0, openTag.length).toLowerCase() === openTag
      ) {
        preserveAdjacentCode(textNode, match);
      }
      textNode.setTextContent(
        styled ? readStyledText(textNode, match[1]) : match[1]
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

const COLOR_ATTRIBUTES = /(?:[ \t]+data-(?:color|highlight)="[^"\n]*")+/;
const COLOR_SPAN_OPEN = new RegExp(`<span${COLOR_ATTRIBUTES.source}>`);
const COLOR_SPAN = new RegExp(
  `<span(${COLOR_ATTRIBUTES.source})>([^\\r\\n]*?)</span>`,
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
  getEndIndex: endOutsideInlineCode,
  importRegExp: COLOR_SPAN,
  regExp: COLOR_SPAN,
  replace: (node, match) => {
    preserveAdjacentCode(node, match);
    const [, attributes, content] = match;
    node.setTextContent(readStyledText(node, content));
    applyStoredColors(node, attributes);
    return node;
  },
  type: 'text-match',
};

const HIGHLIGHTED_COLOR_SPAN = new RegExp(
  String.raw`(?<=(?<!\\)(?:\\\\)*)==${COLOR_SPAN.source}==`,
  'i'
);
const HIGHLIGHTED_COLOR_SPAN_IMPORTER: TextMatchTransformer = {
  ...COLOR_SPAN_IMPORTER,
  importRegExp: HIGHLIGHTED_COLOR_SPAN,
  regExp: HIGHLIGHTED_COLOR_SPAN,
  replace: (node, match) => {
    if (!node.hasFormat('highlight')) node.toggleFormat('highlight');
    return COLOR_SPAN_IMPORTER.replace?.(node, match);
  },
};

const MARK_FORMAT: HtmlTextFormat = {
  closeTag: '</mark>',
  format: 'highlight',
  openTag: '<mark data-highlight="true">',
};

const HIGHLIGHT_MARK_IMPORTER = createHtmlTextFormatImporter(
  MARK_FORMAT,
  /<mark data-highlight="true">([^\r\n]*?)<\/mark>/i,
  true
);

const ENTITY_SUFFIX = String.raw`#(?:\d+|x[\da-f]+);|[a-z][a-z\d]*;`;
const ENTITY_AMPERSAND = new RegExp(`&(?=${ENTITY_SUFFIX})`, 'gi');
const ESCAPED_LITERAL_ENTITY = new RegExp(
  `&#38;(${ENTITY_SUFFIX})|(?:&#92;)+`,
  'i'
);

const LITERAL_ENTITY_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: ESCAPED_LITERAL_ENTITY,
  regExp: ESCAPED_LITERAL_ENTITY,
  replace: (node, [match, suffix]) => {
    // Keep the entity spelling together in a new node so the enclosing
    // Markdown import cannot unescape it a second time.
    node.replace(
      $createTextNode(suffix ? `&${suffix}` : match.replaceAll('&#92;', '\\'))
        .setFormat(node.getFormat())
        .setStyle(node.getStyle())
    );
  },
  type: 'text-match',
};

// Attribute assignments contain single equals signs that can interrupt
// Lexical's delimiter scan for a surrounding ==highlight== run.
const HIGHLIGHT_PAYLOAD = String.raw`(?:${COLOR_SPAN_OPEN.source}|\\.|=(?!=)|[^<=\\\r\n\x60]|(?!${COLOR_SPAN_OPEN.source})<)`;
const HIGHLIGHT_RUN = new RegExp(
  String.raw`(?<!=)(?<=(?<!\\)(?:\\\\)*)==(?=\S)(?=${HIGHLIGHT_PAYLOAD}*?(?:${COLOR_SPAN_OPEN.source}|&#(?:38|61);))(${HIGHLIGHT_PAYLOAD}+?)(?<!\s)==(?![=])`,
  'i'
);

const HIGHLIGHT_RUN_IMPORTER: TextMatchTransformer = {
  dependencies: [],
  importRegExp: HIGHLIGHT_RUN,
  regExp: HIGHLIGHT_RUN,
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

function colorTag(node: TextNode, external: boolean): HtmlTagPair | undefined {
  if (node.hasFormat('code')) return undefined;
  const { color, highlight } = readTextStyleColors(node);
  if (external) {
    if (!highlight) return undefined;
    const previous = node.getPreviousSibling();
    // Keep native delimiters open when the preceding code moved its trailing
    // spaces outside the backticks and shares a format with this text.
    if (
      $isTextNode(previous) &&
      previous.hasFormat('code') &&
      /\s$/.test($readExportText(previous)) &&
      (['bold', 'italic', 'strikethrough', 'highlight'] as const).some(
        (format) => previous.hasFormat(format) && node.hasFormat(format)
      )
    ) {
      return undefined;
    }
    return MARK_FORMAT;
  }

  const colorAttribute = color ? ' data-color="' + color + '"' : '';
  const highlightAttribute =
    highlight && highlight !== DEFAULT_HIGHLIGHT_COLOR
      ? ' data-highlight="' + highlight + '"'
      : '';
  const attributes = colorAttribute + highlightAttribute;
  if (attributes) {
    return { openTag: '<span' + attributes + '>', closeTag: '</span>' };
  }
}

function exportHtmlFormattedText(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string | null {
  const tags: HtmlTagPair[] = HTML_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  const wrapper = colorTag(node, external);
  const raw = $readExportText(node);
  const plainHighlight = !node.hasFormat('code') && node.hasFormat('highlight');
  const protectedText =
    wrapper || plainHighlight
      ? raw.replace(ENTITY_AMPERSAND, '&#38;').replaceAll('==', '&#61;&#61;')
      : raw;
  if (!wrapper && protectedText === raw) {
    return tags.length
      ? wrapInsideMarkdownTags(exportFormat(node, node.getTextContent()), tags)
      : null;
  }
  if (!raw) return '';

  const content = wrapper
    ? protectedText
        .replace(
          /<\/?(?:span|mark|strong|em|s|u|sup|sub)\b/gi,
          (tag) => '&#60;' + tag.slice(1)
        )
        .replace(/[\\*_~\x60[\]]/g, (char) => '&#' + char.charCodeAt(0) + ';')
    : protectedText;
  const previous = node.getPreviousSibling();
  const beforeCode = previous?.getPreviousSibling();
  // When code adds italic inside an existing bold run, closing both before
  // a wrapper can produce an ambiguous ***. Let native export close bold.
  const continueBold =
    wrapper !== undefined &&
    !/^\s/.test(raw) &&
    node.hasFormat('bold') &&
    !node.hasFormat('italic') &&
    !node.hasFormat('strikethrough') &&
    $isTextNode(previous) &&
    previous.hasFormat('code') &&
    previous.hasFormat('bold') &&
    previous.hasFormat('italic') &&
    !previous.hasFormat('strikethrough') &&
    !previous.hasFormat('highlight') &&
    /^\S(?:[\s\S]*\S)?$/.test($readExportText(previous)) &&
    $isTextNode(beforeCode) &&
    beforeCode.hasFormat('bold') &&
    !beforeCode.hasFormat('italic') &&
    !beforeCode.hasFormat('strikethrough') &&
    /\S$/.test($readExportText(beforeCode));
  const view = new Proxy(node, {
    get(target, key, receiver) {
      if (wrapper && key === 'hasFormat') {
        return (format: TextFormatType) => continueBold && format === 'bold';
      }
      if (key === 'isSelected') return () => false;
      if (key === 'getTextContent') return () => content;
      return Reflect.get(target, key, receiver);
    },
  });
  const markdown = exportFormat(view, content);
  if (wrapper) {
    const formats = STYLED_TEXT_FORMATS.filter(
      ({ format }) =>
        node.hasFormat(format) && !(continueBold && format === 'bold')
    );
    return wrapInsideMarkdownTags(
      markdown,
      [wrapper, ...formats],
      !external && plainHighlight
    );
  }
  return tags.length ? wrapInsideMarkdownTags(markdown, tags) : markdown;
}

export function wrapTextWithHtmlFormats(
  node: TextNode,
  external: boolean,
  exportFormat: ExportTextFormat
): string {
  return (
    exportHtmlFormattedText(node, external, exportFormat) ??
    exportFormat(node, node.getTextContent())
  );
}

function createHtmlTextFormatExporter(external: boolean): TextMatchTransformer {
  return {
    dependencies: [],
    export: (node: LexicalNode, _exportChildren, exportFormat) =>
      $isTextNode(node)
        ? exportHtmlFormattedText(node, external, exportFormat)
        : null,
    regExp: /$a/,
    type: 'text-match',
  };
}

export const HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(false),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHTED_COLOR_SPAN_IMPORTER,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  HIGHLIGHT_MARK_IMPORTER,
  PRESERVED_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];

export const EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(true),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHTED_COLOR_SPAN_IMPORTER,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(
    MARK_FORMAT,
    /<mark(?: data-highlight="true")?>([^\r\n]*?)<\/mark>/i,
    true
  ),
  PRESERVED_CODE_IMPORTER,
  LITERAL_ENTITY_IMPORTER,
];
