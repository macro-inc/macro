import { type Accessor, createEffect, onCleanup } from 'solid-js';

/**
 * The highlights find draws its matches with, styled by
 * `::highlight(find-match)` and `::highlight(find-match-active)` in
 * index.css under `[data-find-highlights]`. A CSS highlight paints text
 * without touching the DOM, so rendered rows, their editors and their
 * measured heights stay exactly as they are.
 */
const MATCH = 'find-match';
/** The find bar, whose own text changes are never matches to draw. */
const FIND_BAR_SELECTOR = '[data-find-bar]';
const ACTIVE = 'find-match-active';

/** Each mounted find's ranges; a page has one highlight registry. */
const drawn = new Map<object, { matches: Range[]; active: Range[] }>();

function redraw() {
  if (typeof CSS === 'undefined' || !('highlights' in CSS)) return;
  const all = [...drawn.values()];
  const matches = all.flatMap((ranges) => ranges.matches);
  const active = all.flatMap((ranges) => ranges.active);
  if (matches.length === 0) CSS.highlights.delete(MATCH);
  else CSS.highlights.set(MATCH, new Highlight(...matches));
  if (active.length === 0) CSS.highlights.delete(ACTIVE);
  else {
    const highlight = new Highlight(...active);
    // Drawn over the plain matches it overlaps.
    highlight.priority = 1;
    CSS.highlights.set(ACTIVE, highlight);
  }
}

const escapeRegExp = (text: string) =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/**
 * What find matches for `words`: the words in order, each the start of a word
 * in the text (as the channel search's prefix match reads them), ignoring
 * case and the spacing between them. Undefined when there is nothing to find.
 */
export function findTextPattern(words: string): RegExp | undefined {
  const parts = words.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return undefined;
  return new RegExp(
    `(?<![\\p{L}\\p{N}_])${parts.map(escapeRegExp).join('\\s+')}`,
    'giu'
  );
}

/** Whether `text` holds a match of `pattern`. */
export function textMatches(text: string, pattern: RegExp): boolean {
  pattern.lastIndex = 0;
  const found = pattern.test(text);
  pattern.lastIndex = 0;
  return found;
}

/** Elements that start a line, so text on either side never reads as one. */
const BLOCK_TAGS = new Set([
  'P',
  'DIV',
  'LI',
  'UL',
  'OL',
  'H1',
  'H2',
  'H3',
  'H4',
  'H5',
  'H6',
  'BLOCKQUOTE',
  'PRE',
  'TR',
  'TD',
  'TH',
  'BR',
]);

type Segment = { node: Text; start: number };

/** Display classes that make an element a box of its own. */
const BOX_CLASSES = [
  'block',
  'flex',
  'grid',
  'table',
  'flow-root',
  'list-item',
];
/** Display classes whose children are laid out as boxes (flex or grid items). */
const ROW_CLASSES = ['flex', 'inline-flex', 'grid', 'inline-grid'];
const INLINE_CLASSES = ['inline', 'inline-block', 'inline-flex', 'contents'];

/**
 * How an element lays out its text: in line with what's around it, as a box
 * of its own (a block, or an item of a flex or grid row, such as a sender's
 * name beside the time), or not at all. A box's text never runs into its
 * neighbours', so "Ada" and "Yesterday" side by side read as two words.
 * It goes by tags and display classes, not computed styles: reading styles
 * from a list that keeps rendering forces a style pass on every read.
 */
function layoutOf(element: Element): 'inline' | 'block' | 'none' {
  if (element.tagName === 'BR') return 'block';
  const classes = element.classList;
  // Hidden, or there only for screen readers.
  if (
    element.hasAttribute('hidden') ||
    classes.contains('sr-only') ||
    classes.contains('hidden')
  )
    return 'none';
  const parent = element.parentElement?.classList;
  if (parent && ROW_CLASSES.some((name) => parent.contains(name)))
    return 'block';
  if (INLINE_CLASSES.some((name) => classes.contains(name))) return 'inline';
  if (BOX_CLASSES.some((name) => classes.contains(name))) return 'block';
  return BLOCK_TAGS.has(element.tagName) ? 'block' : 'inline';
}

/** Elements whose text is never shown, or belongs to another row. */
export type SkipElement = (element: Element) => boolean;

const NEVER_SHOWN = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT']);

function rootText(
  root: Node,
  skip?: SkipElement
): { text: string; segments: Segment[] } {
  let text = '';
  const segments: Segment[] = [];
  const walk = (node: Node) => {
    for (const child of node.childNodes) {
      if (child instanceof Text) {
        segments.push({ node: child, start: text.length });
        text += child.data;
      } else if (child instanceof Element) {
        if (NEVER_SHOWN.has(child.tagName) || skip?.(child)) continue;
        const layout = layoutOf(child);
        if (layout === 'none') continue;
        const block = layout === 'block';
        if (block) text += '\u0000';
        walk(child);
        if (block) text += '\u0000';
      }
    }
  };
  walk(root);
  return { text, segments };
}

function position(segments: Segment[], offset: number, atEnd: boolean) {
  for (const segment of segments) {
    const inside = offset - segment.start;
    const length = segment.node.data.length;
    if (inside >= 0 && (atEnd ? inside <= length : inside < length))
      return { node: segment.node, offset: inside };
  }
  return undefined;
}

/**
 * The text an element renders, as find reads it: its text nodes in order,
 * with a break between blocks so text on either side never reads as one,
 * leaving out what `skip` names.
 */
export function renderedText(root: Node, skip?: SkipElement): string {
  return rootText(root, skip).text;
}

/** The ranges of `pattern`'s matches in the text under `root`. */
export function findTextRanges(
  root: Node,
  pattern: RegExp,
  skip?: SkipElement
): Range[] {
  const { text, segments } = rootText(root, skip);
  const ranges: Range[] = [];
  for (const match of text.matchAll(pattern)) {
    if (match[0].length === 0) continue;
    const from = position(segments, match.index, false);
    const to = position(segments, match.index + match[0].length, true);
    if (!from || !to) continue;
    const range = document.createRange();
    range.setStart(from.node, from.offset);
    range.setEnd(to.node, to.offset);
    ranges.push(range);
  }
  return ranges;
}

/** A rendered piece of text find may highlight, with the match it belongs to. */
export type FindHighlightTarget = {
  key: string;
  element: Element;
  /** Elements inside it whose text is not its own. */
  skip?: SkipElement;
};

type FindHighlightOptions = {
  /** Where the rendered matches are; watched for rows that come and go. */
  root: Accessor<HTMLElement | undefined>;
  /** What to highlight; nothing when undefined. */
  pattern: Accessor<RegExp | undefined>;
  /** The rendered elements under `root` that hold matchable text. */
  targets: (root: HTMLElement) => Iterable<FindHighlightTarget>;
  /** Whether a target's key is a match; every target when omitted. */
  includes?: (key: string) => boolean;
  /** The key of the match drawn stronger. */
  activeKey: Accessor<string | undefined>;
};

/**
 * Highlights every match rendered under `root`, the active one stronger, and
 * draws again whenever rows mount or unmount (a virtual list's range
 * changes) or their text renders, without changing the DOM it reads.
 */
export function createFindHighlights(options: FindHighlightOptions): void {
  const owner = {};

  const draw = () => {
    const root = options.root();
    const pattern = options.pattern();
    if (!root || !pattern) {
      if (drawn.delete(owner)) redraw();
      return;
    }
    const activeKey = options.activeKey();
    const matches: Range[] = [];
    const active: Range[] = [];
    for (const target of options.targets(root)) {
      if (options.includes && !options.includes(target.key)) continue;
      const ranges = findTextRanges(target.element, pattern, target.skip);
      if (target.key === activeKey) active.push(...ranges);
      else matches.push(...ranges);
    }
    drawn.set(owner, { matches, active });
    redraw();
  };

  createEffect(() => {
    draw();
    const root = options.root();
    if (!root || !options.pattern()) return;
    // Rows the list mounts, and text that renders into them after mounting,
    // drawn once per frame however many changes it brings. Highlights never
    // change the DOM, so drawing can't trigger itself; the find bar's own
    // field and count are not rows.
    let frame: number | undefined;
    const schedule = () => {
      if (frame !== undefined) return;
      frame = requestAnimationFrame(() => {
        frame = undefined;
        draw();
      });
    };
    const observer = new MutationObserver((mutations) => {
      const inRows = mutations.some(
        (mutation) =>
          !(
            mutation.target instanceof Element
              ? mutation.target
              : mutation.target.parentElement
          )?.closest(FIND_BAR_SELECTOR)
      );
      if (inRows) schedule();
    });
    observer.observe(root, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    onCleanup(() => {
      observer.disconnect();
      if (frame !== undefined) cancelAnimationFrame(frame);
    });
  });

  onCleanup(() => {
    if (drawn.delete(owner)) redraw();
  });
}
