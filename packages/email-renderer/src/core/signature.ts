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
  const classes = tree.attr(node, 'class')?.split(HTML_WHITESPACE) ?? [];
  const id = tree.attr(node, 'id');
  const marks = (names: string[]) =>
    names.some((name) => classes.includes(name) || id === name);
  return (
    marks(SIGNATURE_CLASSES.concat(SIGNATURE_IDS)) ||
    (quoted && marks(SIGNATURE_CLASSES.concat(SIGNATURE_IDS).map(QUOTED)))
  );
}

/** Nothing a reader sees: whitespace, no-break and zero-width spaces. */
const BLANK = /^[\s​-‍]*$/;
const NOT_CONTENT = new Set(['head', 'style', 'title', 'script', 'template']);
const WIDE_PX = 480;
const WIDE_PERCENT = 90;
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

/** True when the table declares a page-wide width in HTML or inline CSS. */
function isWide<N>(tree: HtmlTree<N>, table: N): boolean {
  const widths = [tree.attr(table, 'width') ?? ''];
  for (const match of (tree.attr(table, 'style') ?? '').matchAll(
    /(?:^|;)\s*(?:min-)?width\s*:\s*([^;]*)/gi
  ))
    widths.push(match[1]);
  return widths.some((width) => {
    const match = width.trim().match(/^(\d*\.?\d+)\s*([a-z%]*)/i);
    if (!match) return false;
    const value = Number(match[1]);
    const unit = match[2].toLowerCase();
    if (unit === '%') return value >= WIDE_PERCENT;
    return value * (PX_PER_UNIT[unit] ?? 0) >= WIDE_PX;
  });
}

/**
 * True when a table lays out the email, making it a designed email rather
 * than a message. Tables inside a signature block don't count. Nor does a
 * narrow table after all of the message's text: an unmarked signature, such
 * as classic Outlook's or Apple Mail's on a Mac, or a pasted signature card.
 * A table is narrow unless it declares a width of at least 480px or 90%.
 */
export function hasLayoutTable<N>(tree: HtmlTree<N>, root: N): boolean {
  let seenText = false;
  let trailingTables = false;
  const pending = Array.from(tree.children(root)).reverse();
  while (pending.length) {
    const node = pending.pop()!;
    const text = tree.text(node);
    if (text !== undefined) {
      if (BLANK.test(text)) continue;
      // Text after a narrow table makes it part of the message's layout.
      if (trailingTables) return true;
      seenText = true;
      continue;
    }
    const tag = tree.tag(node);
    if (!tag || NOT_CONTENT.has(tag) || isSignature(tree, node)) continue;
    if (tag === 'table') {
      if (!seenText || isWide(tree, node)) return true;
      trailingTables = true;
      continue;
    }
    const children = tree.children(node);
    for (let index = children.length - 1; index >= 0; index--)
      pending.push(children[index]);
  }
  return false;
}
