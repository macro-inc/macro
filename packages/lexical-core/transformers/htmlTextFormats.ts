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
  DEFAULT_HIGHLIGHT_COLOR,
  HIGHLIGHT_COLOR_PROPERTY,
  highlightColorStyleValue,
  isHighlightColorToken,
  isTextColorToken,
  readTextStyleColors,
  TEXT_COLOR_PROPERTY,
  textColorStyleValue,
} from '../textStyle';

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

function wrapInsideMarkdownTags(
  content: string,
  formats: readonly Pick<HtmlTextFormat, 'openTag' | 'closeTag'>[]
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

  const openingTags = formats.map(({ openTag }) => openTag).join('');
  // A literal closing tag in the text must not end its own wrapper.
  if (
    formats.some(
      ({ closeTag }) => closeTag === '</span>' || closeTag === '</mark>'
    )
  ) {
    inner = inner
      .replace(/<\/?(?:span|mark)\b/gi, (tag) => `&#60;${tag.slice(1)}`)
      .replaceAll('==', '&#61;&#61;');
  }
  const closingTags = formats
    .toReversed()
    .map(({ closeTag }) => closeTag)
    .join('');

  return `${prefix}${openingTags}${inner}${closingTags}${suffix}`;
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
  openTag: '<mark>',
};

// Attribute assignments contain single equals signs that can interrupt
// Lexical's delimiter scan for a surrounding ==highlight== run.
const HIGHLIGHT_RUN = new RegExp(
  String.raw`(?<![=\\])==(?=\S)((?:${COLOR_SPAN_OPEN.source}|\\.|=(?!=)|[^<=\\\n]|(?!${COLOR_SPAN_OPEN.source})<)+?)(?<!\s)==(?![=])`,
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
  const { color, highlight } = readTextStyleColors(node);
  return color !== null || highlight !== null;
}

export function wrapTextWithHtmlFormats(
  node: TextNode,
  markdown: string,
  external: boolean
): string {
  return wrapInsideMarkdownTags(markdown, getHtmlTags(node, external));
}

function getHtmlTags(node: TextNode, external: boolean) {
  const formats = HTML_TEXT_FORMATS.filter(({ format }) =>
    node.hasFormat(format)
  );
  const { color, highlight } = readTextStyleColors(node);
  const tags: Pick<HtmlTextFormat, 'openTag' | 'closeTag'>[] = [...formats];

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
      const tags = getHtmlTags(node, external);
      if (tags.length === 0) return null;
      return wrapInsideMarkdownTags(
        exportFormat(node, node.getTextContent()),
        tags
      );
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
];

export const EXTERNAL_HTML_TEXT_FORMAT_TRANSFORMERS = [
  createHtmlTextFormatExporter(true),
  ...HTML_TEXT_FORMAT_IMPORTERS,
  HIGHLIGHT_RUN_IMPORTER,
  COLOR_SPAN_IMPORTER,
  createHtmlTextFormatImporter(MARK_FORMAT),
];
