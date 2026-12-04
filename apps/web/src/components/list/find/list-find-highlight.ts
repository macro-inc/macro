import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import { termRanges } from './list-find-matches';

/**
 * The highlights a list find draws, styled by `::highlight(list-find)` and
 * `::highlight(list-find-active)` in index.css. A CSS highlight paints text
 * without touching the rows' DOM, so virtualized rows, their editors and
 * their selection behave as they do without it.
 */
const MATCH_HIGHLIGHT = 'list-find';
const ACTIVE_HIGHLIGHT = 'list-find-active';

/** The attribute a list puts on each row's element: the row's find key. */
export const LIST_FIND_KEY_ATTRIBUTE = 'data-list-find-key';

type DrawnRanges = { matches: Range[]; active: Range[] };

/** Each open find's ranges; a page has one highlight registry. */
const drawn = new Map<symbol, DrawnRanges>();

function redraw() {
  if (typeof CSS === 'undefined' || !('highlights' in CSS)) return;
  const all = [...drawn.values()];
  const matches = all.flatMap((ranges) => ranges.matches);
  const active = all.flatMap((ranges) => ranges.active);
  if (matches.length === 0) CSS.highlights.delete(MATCH_HIGHLIGHT);
  else CSS.highlights.set(MATCH_HIGHLIGHT, new Highlight(...matches));
  if (active.length === 0) CSS.highlights.delete(ACTIVE_HIGHLIGHT);
  else CSS.highlights.set(ACTIVE_HIGHLIGHT, new Highlight(...active));
}

/** The term's ranges in the matching rows mounted under `root`. */
export function listFindRanges(
  root: Element,
  term: string,
  isMatch: (key: string) => boolean,
  activeKey: string | undefined
): DrawnRanges {
  const matches: Range[] = [];
  const active: Range[] = [];
  for (const row of root.querySelectorAll(`[${LIST_FIND_KEY_ATTRIBUTE}]`)) {
    const key = row.getAttribute(LIST_FIND_KEY_ATTRIBUTE);
    if (!key || !isMatch(key)) continue;
    const ranges = termRanges(row, term);
    if (key === activeKey) active.push(...ranges);
    else matches.push(...ranges);
  }
  return { matches, active };
}

/**
 * Highlights a find's term in the rows on screen as it is typed, and again
 * whenever the virtualizer mounts other rows (a scroll, a page appended) or a
 * row's text changes.
 */
export function createListFindHighlights(options: {
  root: Accessor<HTMLElement | undefined>;
  /** The lower-cased term, or undefined while nothing is highlighted. */
  term: Accessor<string | undefined>;
  isMatch: (key: string) => boolean;
  /** Re-runs the highlights when the match set changes. */
  matchVersion: Accessor<unknown>;
  activeKey: Accessor<string | undefined>;
}) {
  const id = Symbol('list-find');
  let frame: number | undefined;

  const draw = () => {
    frame = undefined;
    const root = options.root();
    const term = options.term();
    if (!root || !term) {
      drawn.delete(id);
    } else {
      drawn.set(
        id,
        listFindRanges(root, term, options.isMatch, options.activeKey())
      );
    }
    redraw();
  };

  // Rows mount and unmount as the list scrolls; one redraw a frame covers a
  // burst of them.
  const schedule = () => {
    if (frame !== undefined) return;
    frame = requestAnimationFrame(draw);
  };

  createEffect(
    on(
      [options.root, options.term, options.matchVersion, options.activeKey],
      ([root, term]) => {
        draw();
        if (!root || !term) return;
        const observer = new MutationObserver(schedule);
        observer.observe(root, {
          childList: true,
          subtree: true,
          characterData: true,
        });
        onCleanup(() => observer.disconnect());
      }
    )
  );

  onCleanup(() => {
    if (frame !== undefined) cancelAnimationFrame(frame);
    drawn.delete(id);
    redraw();
  });
}
