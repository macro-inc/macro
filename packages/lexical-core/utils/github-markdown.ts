/**
 * GitHub-flavored Markdown as GitHub renders it — comments, PR descriptions,
 * bot reviews (CodeRabbit, Dependabot, Copilot) — mixes Markdown with raw
 * HTML that our importer would otherwise show literally. This rewrites that
 * HTML into the Markdown our transformers read, keeping `<details>` for the
 * details transformer (`transformers/details.ts`), so a comment reads the way
 * it does on GitHub. Fenced code and code spans are left untouched.
 */

import { inlineImageTag } from './media';

const FENCE_OPEN = /^ {0,3}(`{3,}|~{3,})/;
const PLACEHOLDER = (index: number) => `\uE000${index}\uE001`;
const PLACEHOLDER_PATTERN = /\uE000(\d+)\uE001/g;
/** Marks where a decorative image was dropped, so its spacing goes with it. */
const DROPPED = '\uE002';
/** Starts the title that carries an `<img>`'s width and height, `{w}x{h}`. */
const SIZE = '\uE003';

/** Images this small are icons: GitHub draws them inline beside text. */
const ICON_MAX_PX = 32;
/** Hosts whose images are decorative badges, never content. */
const DECORATIVE_IMAGE_HOSTS = [
  'storage.googleapis.com/coderabbit_public_assets/',
  'img.shields.io/',
];

const ATTRIBUTE_ENTITIES: Record<string, string> = {
  '&amp;': '&',
  '&quot;': '"',
  '&#39;': "'",
  '&apos;': "'",
  '&lt;': '<',
  '&gt;': '>',
};

const ALERT_LABELS: Record<string, string> = {
  NOTE: 'Note',
  TIP: 'Tip',
  IMPORTANT: 'Important',
  WARNING: 'Warning',
  CAUTION: 'Caution',
};

/** Tags that only group blocks; each becomes a paragraph break. */
const BLOCK_WRAPPER_TAGS =
  'dl|dd|dt|div|p|center|section|article|header|footer|figure|figcaption|ul|ol|table|thead|tbody|tfoot|tr|th|td|caption|h[1-6]';
/** Tags that only style or group inline text, without a Markdown equivalent. */
const INLINE_WRAPPER_TAGS =
  'span|small|big|font|abbr|cite|dfn|var|mark|picture|source';

function decodeAttribute(value: string): string {
  return value.replace(
    /&(?:amp|quot|#39|apos|lt|gt);/g,
    (entity) => ATTRIBUTE_ENTITIES[entity] ?? entity
  );
}

function attribute(attributes: string, name: string): string | undefined {
  const match = attributes.match(
    new RegExp(
      `(?:^|\\s)${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`,
      'i'
    )
  );
  const value = match?.[1] ?? match?.[2] ?? match?.[3];
  return value === undefined ? undefined : decodeAttribute(value);
}

function isDecorativeSource(src: string): boolean {
  return DECORATIVE_IMAGE_HOSTS.some((host) => src.includes(host));
}

function isIconSized(attributes: string): boolean {
  return ['width', 'height'].some((name) => {
    const value = Number.parseInt(attribute(attributes, name) ?? '', 10);
    return Number.isFinite(value) && value <= ICON_MAX_PX;
  });
}

function escapeLinkText(text: string): string {
  return text.replace(/[[\]]/g, '\\$&');
}

/** Percent-encodes what ends a Markdown destination; `encodeURIComponent` keeps parentheses. */
function escapeUrl(url: string): string {
  return url.replace(
    /[\s()]/g,
    (char) =>
      `%${char.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`
  );
}

/** A positive pixel size attribute, as GitHub reads `width="600"`. */
function pixelSize(attributes: string, name: string): number | undefined {
  const value = attribute(attributes, name)?.trim() ?? '';
  if (!/^\d+(?:px)?$/i.test(value)) return undefined;
  const size = Number.parseInt(value, 10);
  return size > 0 ? size : undefined;
}

/**
 * An `<img>` as Markdown: its alt text when it is an icon, else an image. A
 * width or height rides in a marked title until {@link inlineImages} sees
 * whether the image stands on its own line.
 */
function imageTag(attributes: string): string {
  const src = attribute(attributes, 'src');
  const alt = attribute(attributes, 'alt')?.trim() ?? '';
  if (!src || isDecorativeSource(src) || isIconSized(attributes)) {
    return alt || DROPPED;
  }
  const width = pixelSize(attributes, 'width');
  const height = pixelSize(attributes, 'height');
  const size =
    width || height ? ` "${SIZE}${width ?? ''}x${height ?? ''}"` : '';
  return `![${escapeLinkText(alt)}](${escapeUrl(src)}${size})`;
}

/** The width and height a marked title carries, as `{w}x{h}`. */
function titleSize(title: string | undefined): {
  width?: number;
  height?: number;
} {
  if (!title?.startsWith(SIZE)) return {};
  const [width, height] = title
    .slice(SIZE.length)
    .split('x')
    .map((side) => (side ? Number(side) : undefined));
  return { width, height };
}

/**
 * An image the author sized, in the `<m-image>` form the constrained image
 * transformer reads: shown at most that size and never enlarged, with its box
 * reserved while it loads when both sides are known.
 */
function sizedImage(
  alt: string,
  src: string,
  size: { width?: number; height?: number }
): string {
  const { width, height } = size;
  const data = JSON.stringify({
    url: src,
    alt,
    srcType: 'url',
    width: width && height ? width : 0,
    height: width && height ? height : 0,
    constrainedWidth: width,
    constrainedHeight: height,
  });
  // `<` can't close the element early from inside the alt text.
  return `<m-image>${data.replace(/</g, '\\u003c')}</m-image>`;
}

/**
 * An image on a line of its own stays a Markdown image (or a sized
 * `<m-image>`), which imports as a block. One among other text, in a link or
 * in a table row becomes an `<m-inline-image>`, which imports in place, so it
 * shows where GitHub shows it. A decorative badge becomes its alt text.
 */
function inlineImages(line: string, saved: string[]): string {
  // Alt text may hold escaped brackets, as `imageTag` writes them.
  const imageOnly = /^\s*!\[(?:\\.|[^\]\\])*\]\([^)]*\)\s*$/.test(line);
  return line.replace(
    /!\[((?:\\.|[^\]\\])*)\]\(\s*<?([^)\s>]+)>?(?:\s+"([^"]*)")?\s*\)/g,
    (image, alt: string, src: string, title: string | undefined) => {
      if (isDecorativeSource(src)) return alt;
      // Unescape what `imageTag` and table cells escaped: a tag keeps them
      // literal, and the table splitter does not unescape inside a tag.
      // A code span in an attribute was saved behind a placeholder; put it back
      // before the fields go into a tag's JSON, which escapes it there.
      const restore = (value: string) =>
        value.replace(
          PLACEHOLDER_PATTERN,
          (_placeholder, index: string) => saved[Number(index)] ?? ''
        );
      // Restore first: a table cell escaped the pipes of the spans it holds.
      const plainAlt = restore(alt).replace(/\\([[\]|])/g, '$1');
      const url = restore(src).replace(/\\\|/g, '|');
      const size = titleSize(title);
      if (!imageOnly) {
        return inlineImageTag({
          url,
          alt: plainAlt,
          constrainedWidth: size.width,
          constrainedHeight: size.height,
        });
      }
      if (title?.startsWith(SIZE)) return sizedImage(plainAlt, url, size);
      return image;
    }
  );
}

/** Content a pipe-table cell can't hold on one line: the table stays HTML. */
const BLOCK_CELL_CONTENT =
  /<(?:details|summary|hr|pre|table|blockquote|h[1-6])\b|(?:^|\n)\s*\|/i;

/**
 * One table cell's HTML as pipe-table cell text: its blocks and line breaks
 * become `\n`, which the table importer turns back into lines, and its pipes
 * are escaped, so the row stays on one line. Code spans already saved get
 * their pipes escaped too; the splitter unescapes them inside code.
 */
function tableCellText(content: string, saved: string[]): string {
  for (const [, index] of content.matchAll(PLACEHOLDER_PATTERN)) {
    const span = saved[Number(index)];
    if (span !== undefined)
      saved[Number(index)] = span.replace(/(?<!\\)\|/g, '\\|');
  }
  return content
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<li(?:\s[^>]*)?>/gi, '\n- ')
    .replace(/<\/li\s*>/gi, '\n')
    .replace(
      new RegExp(`</?(?:${BLOCK_WRAPPER_TAGS})(?:\\s[^>]*)?/?>`, 'gi'),
      '\n'
    )
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
    .join('\\n')
    .replace(/(?<!\\)\|/g, '\\|');
}

/** The parts of `html` after each opening `tag`, each cut at its closing tag. */
function elementBodies(html: string, tag: string): string[] {
  // Split, not a lazy match, so a missing closing tag costs no backtracking.
  return html
    .split(new RegExp(`<(?:${tag})(?:\\s[^>]*)?>`, 'i'))
    .slice(1)
    .map((part) => part.split(new RegExp(`</(?:${tag})\\s*>`, 'i'))[0] ?? '');
}

/**
 * An HTML `<table>` as a pipe table, so its cells, images included, import
 * as a table. The first row is the header, as GitHub draws it. A table
 * without rows, or with a cell holding blocks or another table, is left for
 * the block rewriting below.
 */
function pipeTable(content: string, saved: string[]): string | undefined {
  const rows = elementBodies(content, 'tr')
    .map((row) => elementBodies(row, 'th|td'))
    .filter((cells) => cells.length > 0);
  if (
    rows.some((cells) => cells.some((cell) => BLOCK_CELL_CONTENT.test(cell)))
  ) {
    return undefined;
  }
  const [header, ...body] = rows.map((cells) =>
    cells.map((cell) => tableCellText(cell, saved))
  );
  if (!header) return undefined;
  const columns = Math.max(header.length, ...body.map((cells) => cells.length));
  const line = (cells: string[]) =>
    `| ${Array.from({ length: columns }, (_, index) => cells[index] ?? '').join(' | ')} |`;
  return [
    line(header),
    line(Array.from({ length: columns }, () => '---')),
    ...body.map(line),
  ].join('\n');
}

/** Wraps `content` in a Markdown delimiter, keeping its edge spaces outside. */
function delimit(delimiter: string, content: string): string {
  const match = content.match(/^(\s*)([\s\S]*?)(\s*)$/);
  const [, leading = '', inner = '', trailing = ''] = match ?? [];
  if (!inner) return content;
  return `${leading}${delimiter}${inner}${delimiter}${trailing}`;
}

function pairedTag(
  text: string,
  tags: string,
  render: (content: string, attributes: string) => string
): string {
  // Innermost first, so nested tags of the same kind each convert.
  const pattern = new RegExp(
    `<(${tags})(\\s[^>]*)?>((?:(?!<(?:${tags})[\\s>])[\\s\\S])*?)</\\1\\s*>`,
    'gi'
  );
  let previous: string;
  let current = text;
  do {
    previous = current;
    current = current.replace(
      pattern,
      (_tag, _name: string, attributes: string | undefined, content: string) =>
        render(content, attributes ?? '')
    );
  } while (current !== previous);
  return current;
}

function convertHtml(prose: string, saved: string[]): string {
  let text = prose
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<img(\s[^>]*)?\/?>/gi, (_tag, attributes: string | undefined) =>
      imageTag(attributes ?? '')
    )
    // Before the formats, so a bold label keeps no stray wrapper at its edge.
    .replace(
      new RegExp(`</?(?:${INLINE_WRAPPER_TAGS})(?:\\s[^>]*)?/?>`, 'gi'),
      ''
    );

  // A dropped icon takes its trailing space along, so `**<icon> Low**`
  // still reads as bold.
  text = text.replace(new RegExp(`${DROPPED}[ \\t]*`, 'g'), '');

  text = pairedTag(text, 'a', (content, attributes) => {
    const href = attribute(attributes, 'href');
    const label = content.trim();
    if (!label) return '';
    if (!href) return label;
    return `[${label}](${escapeUrl(href)})`;
  });
  text = pairedTag(text, 'strong|b', (content) => delimit('**', content));
  text = pairedTag(text, 'em|i', (content) => delimit('*', content));
  text = pairedTag(text, 'del|s|strike', (content) => delimit('~~', content));
  text = pairedTag(text, 'code|kbd|samp|tt', (content) => {
    // A code span shows entities literally, so decode them first; protect
    // it from the rewriting below, as a written code span is.
    const span = delimit('`', decodeAttribute(content).replace(/`/g, "'"));
    saved.push(span);
    return PLACEHOLDER(saved.length - 1);
  });
  text = pairedTag(text, 'ins', (content) => `<u>${content}</u>`);
  text = pairedTag(text, 'table', (content, attributes) => {
    const table = pipeTable(content, saved);
    return table
      ? `\n\n${table}\n\n`
      : `<table${attributes}>${content}</table>`;
  });

  return (
    text
      // Headings: GitHub writes `<h3>Title</h3>`; the level is in the tag.
      .replace(
        /<h([1-6])(?:\s[^>]*)?>([^<\n]*)<\/h\1\s*>/gi,
        (_tag, level: string, content: string) =>
          `\n\n${'#'.repeat(Number(level))} ${content.trim()}\n\n`
      )
      // Attributes on formats our importer reads by their bare tag.
      .replace(/<(sup|sub|u)\s[^>]*>/gi, '<$1>')
      .replace(/<hr\s*\/?>/gi, '\n\n---\n\n')
      .replace(/<li(?:\s[^>]*)?>/gi, '\n- ')
      .replace(/<\/li\s*>/gi, '\n')
      .replace(
        new RegExp(`</?(?:${BLOCK_WRAPPER_TAGS})(?:\\s[^>]*)?/?>`, 'gi'),
        '\n\n'
      )
      // Collapsible sections: each tag on a line of its own, the summary
      // directly under its `<details>`, for the details transformer.
      .replace(/<details(\s[^>]*)?>/gi, '\n\n<details$1>\n')
      .replace(/<summary(?:\s[^>]*)?>/gi, '<summary>')
      .replace(/<\/summary\s*>/gi, '</summary>\n\n')
      .replace(/<\/details\s*>/gi, '\n\n</details>\n\n')
      // `[text](<url>)`: CommonMark's bracketed link destination.
      .replace(
        /\]\(\s*<([^>\n]+)>/g,
        (_match, url: string) => `](${escapeUrl(url.trim())}`
      )
      // `<https://…>`: an autolink, which our importer links bare.
      .replace(/<((?:https?|mailto):[^>\s]+)>/gi, '$1')
  );
}

function convertLines(text: string, saved: string[]): string {
  return (
    text
      .split('\n')
      .map((line) => {
        const alert = line.match(
          /^(\s*>\s*)\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/i
        );
        if (alert) {
          return `${alert[1]}**${ALERT_LABELS[alert[2].toUpperCase()]}**`;
        }
        // A task item whose marker comment was removed: one space after it.
        const task = line.match(/^(\s*[-*+] \[[ xX]\]) {2,}(.*)$/);
        if (task) return `${task[1]} ${task[2]}`;
        // A lone `<br>` is spacing between blocks, not a line break.
        if (/^\s*(?:<br\s*\/?>\s*)+$/i.test(line)) return '';
        if (/^\s*$/.test(line)) return '';
        return inlineImages(line, saved);
      })
      .join('\n')
      // Removals leave runs of blank lines; one separates blocks.
      .replace(/\n{3,}/g, '\n\n')
  );
}

/** Replaces code spans with placeholders, so HTML rewriting skips them. */
function protectCodeSpans(prose: string, saved: string[]): string {
  return prose.replace(
    /(?<!`)(`+)(?!`)(?:(?!\n\s*\n)[\s\S])+?(?<!`)\1(?!`)/g,
    (span) => {
      saved.push(span);
      return PLACEHOLDER(saved.length - 1);
    }
  );
}

function convertProse(prose: string, saved: string[]): string {
  return convertLines(
    convertHtml(protectCodeSpans(prose, saved), saved),
    saved
  );
}

/**
 * Splits Markdown into prose and fenced code blocks, so only prose is
 * rewritten. An unclosed fence runs to the end, as in CommonMark.
 */
function splitFences(markdown: string): { code: boolean; text: string }[] {
  const parts: { code: boolean; text: string }[] = [];
  let prose: string[] = [];
  let fence: string[] | null = null;
  let closing: RegExp | null = null;

  for (const line of markdown.split('\n')) {
    if (fence && closing) {
      fence.push(line);
      if (closing.test(line)) {
        parts.push({ code: true, text: fence.join('\n') });
        fence = null;
        closing = null;
      }
      continue;
    }
    const open = line.match(FENCE_OPEN);
    if (open) {
      parts.push({ code: false, text: prose.join('\n') });
      prose = [];
      fence = [line];
      const marker = open[1];
      closing = new RegExp(
        `^ {0,3}${marker[0] === '`' ? '`' : '~'}{${marker.length},}\\s*$`
      );
      continue;
    }
    prose.push(line);
  }
  if (fence) parts.push({ code: true, text: fence.join('\n') });
  parts.push({ code: false, text: prose.join('\n') });
  return parts;
}

/** Quote content our inline-only `>` importer can't hold: blocks and sections. */
const QUOTED_BLOCK =
  /^\s*(?:#{1,6}\s|[-*+]\s|\d+[.)]\s|<details|<summary|`{3,}|~{3,}|\|)/i;

/**
 * Our `>` importer keeps a quote to inline text, but GitHub quotes hold
 * headings, lists and `<details>` (CodeRabbit's "Review skipped" notice). A
 * quote with block content becomes `<blockquote>`, which the HTML blockquote
 * transformer imports as Markdown, with its own content normalized first. A
 * GitHub alert's `[!NOTE]` marker becomes its bold label.
 */
function liftBlockquotes(markdown: string): string {
  const output: string[] = [];
  let quote: string[] = [];
  let fence: string | null = null;

  const flushQuote = () => {
    if (quote.length === 0) return;
    const inner = quote.map((line) => line.replace(/^\s*> ?/, ''));
    if (inner.some((line) => QUOTED_BLOCK.test(line))) {
      const alert = inner[0]?.match(
        /^\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/i
      );
      if (alert) inner[0] = `**${ALERT_LABELS[alert[1].toUpperCase()]}**\n`;
      output.push(
        '',
        '<blockquote>',
        normalizeGithubMarkdown(inner.join('\n')),
        '</blockquote>',
        ''
      );
    } else {
      // Inline quotes import as they are; their alert marker is a line.
      output.push(...quote);
    }
    quote = [];
  };

  for (const line of markdown.split('\n')) {
    const fenceMarker = line.match(FENCE_OPEN)?.[1];
    if (fence) {
      if (fenceMarker?.startsWith(fence)) fence = null;
      output.push(line);
      continue;
    }
    if (/^\s{0,3}>/.test(line)) {
      quote.push(line);
      continue;
    }
    flushQuote();
    if (fenceMarker) fence = fenceMarker;
    output.push(line);
  }
  flushQuote();
  return output.join('\n');
}

export function normalizeGithubMarkdown(markdown: string): string {
  const saved: string[] = [];
  const lifted = liftBlockquotes(markdown.replace(/\r\n?/g, '\n'));
  const normalized = splitFences(lifted)
    .map((part) =>
      part.code ? `\n${part.text}\n` : convertProse(part.text, saved)
    )
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  return normalized.replace(
    PLACEHOLDER_PATTERN,
    (_placeholder, index: string) => saved[Number(index)] ?? ''
  );
}
