/**
 * The read-only view of an HTML tree that signature and layout detection
 * need, so the same rules run on parse5 nodes and on the browser DOM.
 */
export interface HtmlTree<N> {
  children(node: N): ArrayLike<N>;
  /** Lowercase tag name, or undefined when the node is not an element. */
  tag(node: N): string | undefined;
  /** Text content, or undefined when the node is not a text node. */
  text(node: N): string | undefined;
  attr(node: N, name: string): string | null | undefined;
}

/** Classes that mark an email's signature block. */
const SIGNATURE_CLASSES = [
  'gmail_signature',
  'macro-email-signature',
  // Thunderbird
  'moz-signature',
];
/** Ids that mark an email's signature block. */
const SIGNATURE_IDS = [
  // Outlook on the web and new Outlook for Windows and Mac
  'Signature',
  // Outlook for iOS and Android
  'ms-outlook-mobile-signature',
  // Apple Mail on iOS
  'AppleMailSignature',
];
// Outlook prefixes ids and classes with x_ in the messages it quotes.
const QUOTED = (name: string) => `x_${name}`;

const HTML_WHITESPACE = /[\t\n\f\r ]+/;

/**
 * True when `node` is a signature block. With `quoted`, a copy of one inside a
 * message Outlook quoted counts too.
 */
export function isSignature<N>(
  tree: HtmlTree<N>,
  node: N,
  quoted = true
): boolean {
  const id = tree.attr(node, 'id');
  const marks = (names: string[]) =>
    hasClass(tree, node, names) || names.some((name) => id === name);
  return (
    marks(SIGNATURE_CLASSES.concat(SIGNATURE_IDS)) ||
    (quoted && marks(SIGNATURE_CLASSES.concat(SIGNATURE_IDS).map(QUOTED)))
  );
}

/** Ids and classes of the header Outlook puts above the message it quotes. */
const OUTLOOK_HISTORY_IDS = ['divRplyFwdMsg', 'replyForwardMsg'];
const OUTLOOK_HISTORY_CLASSES = ['OutlookMessageHeader'];

/*
 * The two rules below cover a run of siblings, not one node: a node belongs
 * to the run when it or any earlier sibling starts it. HtmlTree has no
 * sibling access, so each rule scans a parent's children once, in order, and
 * returns the index of the child that starts the run, or -1 when none does.
 * That child and every later sibling of it are covered. One pass per parent
 * also avoids a walk back through the earlier siblings of every node.
 */

/**
 * Index of the first child of `parent` that is a plain-text signature
 * delimiter: an element or text whose trimmed text is `--`. Everything from
 * it to the end of `parent` is signature. -1 when there is none.
 */
export function signatureDelimiterIndex<N>(
  tree: HtmlTree<N>,
  parent: N
): number {
  return Array.from(tree.children(parent)).findIndex((child) => {
    const text =
      tree.tag(child) === undefined ? tree.text(child) : textOf(tree, child);
    return text?.trim() === '--';
  });
}

/**
 * Index of the first child of `parent` that is the header Outlook puts above
 * quoted history (`#divRplyFwdMsg`, `#replyForwardMsg` or
 * `.OutlookMessageHeader`). Everything from it to the end of `parent` is
 * quoted history. -1 when there is none.
 */
export function outlookHistoryIndex<N>(tree: HtmlTree<N>, parent: N): number {
  return Array.from(tree.children(parent)).findIndex((child) => {
    const id = tree.attr(child, 'id');
    return (
      tree.tag(child) !== undefined &&
      (OUTLOOK_HISTORY_IDS.some((name) => id === name) ||
        hasClass(tree, child, OUTLOOK_HISTORY_CLASSES))
    );
  });
}

/** Nothing a reader sees: whitespace, no-break and zero-width spaces. */
const BLANK = /^[\s\u200b-\u200d]*$/;
const NOT_CONTENT = new Set(['head', 'style', 'title', 'script', 'template']);
/** Inline styles that hide a preheader or other text from the reader. */
const HIDDEN =
  /(?:^|;)\s*(?:display\s*:\s*none|visibility\s*:\s*hidden|mso-hide\s*:\s*all|opacity\s*:\s*0(?:\.0*)?\s*(?:;|$|!)|(?:max-height|font-size)\s*:\s*0(?:px)?\s*(?:;|$|!))/i;
/** Classes of the containers Gmail and Macro put quoted messages in. */
const QUOTE_CLASSES = ['gmail_quote', 'gmail_quote_container', 'macro_quote'];
const WIDE_PX = 480;
const WIDE_PERCENT = 90;
/** More text than a signature holds, even with a confidentiality notice. */
const SIGNATURE_MAX_TEXT = 800;
const PX_PER_UNIT: Record<string, number> = {
  '': 1,
  px: 1,
  pt: 4 / 3,
  pc: 16,
  in: 96,
  cm: 96 / 2.54,
  mm: 96 / 25.4,
  em: 16,
  rem: 16,
};
/**
 * A width declaration in a style attribute or a rule body. Anchoring it to the
 * start of a declaration skips border-width, max-device-width and the
 * conditions of a media query.
 */
const WIDTH = /(?:^|[{;])\s*(min-|max-)?width\s*:\s*([^;}]*)/gi;

/**
 * True when a declared width is page-wide: at least 480px, or at least 90%
 * when `percent`. Units we can't convert (vw, ch) count as wide.
 */
function isWideWidth(width: string, percent: boolean): boolean {
  const match = width.trim().match(/^(\d*\.?\d+)\s*([a-z%]*)/i);
  if (!match) return false;
  const value = Number(match[1]);
  const unit = match[2].toLowerCase();
  if (unit === '%') return percent && value >= WIDE_PERCENT;
  const scale = PX_PER_UNIT[unit];
  return scale === undefined || value * scale >= WIDE_PX;
}

/**
 * Widths an element declares in its HTML attribute and inline style. A
 * max-width counts only when `caps`: on the table it bounds a page, but inside
 * a signature card it only caps a block.
 */
function widths<N>(tree: HtmlTree<N>, node: N, caps: boolean): string[] {
  const style = tree.attr(node, 'style') ?? '';
  return [
    tree.attr(node, 'width') ?? '',
    ...Array.from(style.matchAll(WIDTH))
      .filter((match) => caps || match[1]?.toLowerCase() !== 'max-')
      .map((match) => match[2]),
  ];
}

function hasClass<N>(tree: HtmlTree<N>, node: N, names: string[]): boolean {
  const classes = tree.attr(node, 'class')?.split(HTML_WHITESPACE) ?? [];
  return names.some((name) => classes.includes(name));
}

function descendants<N>(tree: HtmlTree<N>, root: N): N[] {
  const result: N[] = [];
  const pending = Array.from(tree.children(root));
  while (pending.length) {
    const node = pending.pop()!;
    result.push(node);
    pending.push(...Array.from(tree.children(node)));
  }
  return result;
}

/** Recognize reply history; readers can also treat unmarked blockquotes as quotes. */
export function isQuoteContainer<N>(
  tree: HtmlTree<N>,
  node: N,
  unmarkedBlockquotes = true
): boolean {
  return (
    (tree.tag(node) === 'blockquote' &&
      (unmarkedBlockquotes || tree.attr(node, 'type') === 'cite')) ||
    hasClass(tree, node, QUOTE_CLASSES)
  );
}

/** True when the reader can't see the element: a preheader, say. */
export function isHidden<N>(tree: HtmlTree<N>, node: N): boolean {
  return (
    tree.attr(node, 'hidden') != null ||
    HIDDEN.test(tree.attr(node, 'style') ?? '')
  );
}

function textOf<N>(tree: HtmlTree<N>, root: N): string {
  return descendants(tree, root)
    .map((node) => tree.text(node) ?? '')
    .join('');
}

/**
 * True when a table can't be a signature: it, or any table or cell inside it,
 * declares a page-wide width, or it holds more text than a signature does.
 * Only the table's own percentage counts; a 100% cell inside a narrow card is
 * still narrow.
 */
function isPageTable<N>(tree: HtmlTree<N>, table: N): boolean {
  if (widths(tree, table, true).some((width) => isWideWidth(width, true)))
    return true;
  const wideInside = descendants(tree, table).some(
    (node) =>
      ['table', 'td', 'th', 'div'].includes(tree.tag(node) ?? '') &&
      widths(tree, node, false).some((width) => isWideWidth(width, false))
  );
  return (
    wideInside ||
    textOf(tree, table).replace(/\s+/g, ' ').trim().length > SIGNATURE_MAX_TEXT
  );
}

/**
 * True when a table lays out the email, making it a designed email rather
 * than a message. Tables inside a signature block don't count. Nor does a
 * narrow table after all of the message's visible text: an unmarked
 * signature, such as classic Outlook's or Apple Mail's on a Mac, or a pasted
 * signature card. A table is narrow unless it or a table or cell inside it
 * declares a width of at least 480px (or the table at least 90%), and it holds
 * no more text than a signature. A style sheet that sizes anything page-wide,
 * or a table inside a quoted message, rules the exception out.
 */
export function hasLayoutTable<N>(tree: HtmlTree<N>, root: N): boolean {
  const designed = descendants(tree, root).some(
    (node) =>
      tree.tag(node) === 'style' &&
      Array.from(textOf(tree, node).matchAll(WIDTH)).some((match) =>
        isWideWidth(match[2], false)
      )
  );
  let seenText = false;
  let trailingTables = false;
  const pending = Array.from(tree.children(root), (node) => ({
    node,
    quoted: false,
    hidden: false,
  })).reverse();
  while (pending.length) {
    const { node, quoted, hidden } = pending.pop()!;
    const text = tree.text(node);
    if (text !== undefined) {
      if (hidden || BLANK.test(text)) continue;
      // Text after a narrow table makes it part of the message's layout.
      if (trailingTables) return true;
      seenText = true;
      continue;
    }
    const tag = tree.tag(node);
    if (!tag || NOT_CONTENT.has(tag) || isSignature(tree, node)) continue;
    if (tag === 'table') {
      if (!seenText || designed || quoted || isPageTable(tree, node))
        return true;
      trailingTables = true;
      continue;
    }
    const state = {
      quoted: quoted || isQuoteContainer(tree, node),
      // Hidden text, such as a preheader, isn't the message's text; tables
      // inside it still count.
      hidden: hidden || isHidden(tree, node),
    };
    const children = tree.children(node);
    for (let index = children.length - 1; index >= 0; index--)
      pending.push({ node: children[index], ...state });
  }
  return false;
}
