import {
  type FindHighlightTarget,
  renderedText,
} from '@core/component/find-highlights';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';

/**
 * Find over the text a list's rows render, for any view. A row marks the
 * element that renders it with {@link findRow}: its key (the row's id) and
 * its revision (what changes when its content does). The index reads each
 * row's text from the DOM as the row mounts or changes, in idle time and
 * within a budget per chunk, and keeps it, bounded, after the row unmounts,
 * so a virtual list's rows stay findable by what they showed. Find matches
 * a row's indexed text while its revision is current; a row never mounted,
 * or changed since, falls back to the view's own text for it.
 *
 * Rendering unmounted rows offscreen to read their text was ruled out: a
 * row's component fetches (previews, names, profiles), loads images and
 * builds an editor per message, so a hidden render of a long history would
 * cost seconds of main-thread work and send requests no one asked for.
 */

/** The attribute that marks the element rendering a row, by its key. */
const ROW_ATTRIBUTE = 'data-find-row';
/** The attribute carrying a row's revision. */
const REVISION_ATTRIBUTE = 'data-find-revision';
/** The attribute marking controls inside a row that aren't its text. */
const SKIP_ATTRIBUTE = 'data-find-skip';
const ROW_SELECTOR = `[${ROW_ATTRIBUTE}]`;
/** How many rows' text the index keeps; the least recently read go first. */
const DEFAULT_MAX_ROWS = 5000;
/** How much text it keeps in all, in characters (about 4 MB). */
const DEFAULT_MAX_CHARS = 2_000_000;
/** How long one chunk of reading may take before yielding the frame. */
const CHUNK_BUDGET_MS = 4;

/**
 * The attributes that mark an element as rendering a row: spread them on the
 * row's element, and on any element inside another row's element whose text
 * is this row's (a thread's reply inside its root's row).
 */
export function findRow(key: string, revision?: string) {
  return {
    [ROW_ATTRIBUTE]: key,
    ...(revision === undefined ? {} : { [REVISION_ATTRIBUTE]: revision }),
  };
}

/**
 * The attribute marking an element inside a row as controls, not the row's
 * text (a toolbar shown on hover), which find never reads or highlights.
 */
export function findSkip() {
  return { [SKIP_ATTRIBUTE]: '' };
}

type Entry = { revision: string | undefined; text: string };

export type RenderedTextIndex = {
  /**
   * The text the row last rendered, while `revision` is the one it rendered
   * with; undefined for a row not read yet, or changed since.
   */
  textOf: (key: string, revision?: string) => string | undefined;
  /** Changes whenever rows' text is read. */
  version: Accessor<number>;
  /** The mounted rows' elements, for highlights over their own text. */
  targets: (root: HTMLElement) => Iterable<FindHighlightTarget>;
  /** What the index holds and has spent reading it. */
  stats: () => { rows: number; chars: number; reads: number; readMs: number };
};

type RenderedTextIndexOptions = {
  /** Where the rows render; watched for rows mounting and changing. */
  root: Accessor<HTMLElement | undefined>;
  /** Whether to read rows; the index keeps what it has while off. */
  enabled: Accessor<boolean>;
  /** How many rows' text to keep. */
  maxRows?: number;
  /** How many characters of text to keep in all. */
  maxChars?: number;
};

const keyOf = (element: Element) => element.getAttribute(ROW_ATTRIBUTE);

const rowSelector = (key: string) =>
  `[${ROW_ATTRIBUTE}="${key.replace(/["\\]/g, '\\$&')}"]`;

/** An element inside another element of its own row, read with that one. */
const insideItsRow = (element: Element, key: string) =>
  !!element.parentElement?.closest(rowSelector(key));

/**
 * What a row's text leaves out: another row's element inside it (its text
 * is that row's), controls marked with {@link findSkip}, and an editor open
 * on the row (a draft, not what the row shows).
 */
const otherRow =
  (key: string) =>
  (element: Element): boolean => {
    if (element.hasAttribute(SKIP_ATTRIBUTE)) return true;
    if (element.getAttribute('contenteditable') === 'true') return true;
    const other = keyOf(element);
    return other !== null && other !== key;
  };

/** The row `node` is in, if any. */
function rowOf(node: Node, into: Set<Element>) {
  const element = node instanceof Element ? node : node.parentElement;
  const row = element?.closest(ROW_SELECTOR);
  if (row) into.add(row);
}

/** The rows a node added brings: the row it's in and any it contains. */
function rowsAdded(node: Node, into: Set<Element>) {
  rowOf(node, into);
  if (node instanceof Element)
    for (const inner of node.querySelectorAll(ROW_SELECTOR)) into.add(inner);
}

const idle = (run: (deadline: () => boolean) => void) => {
  if (typeof requestIdleCallback === 'function') {
    const handle = requestIdleCallback((deadline) =>
      run(() => deadline.timeRemaining() > 0)
    );
    return () => cancelIdleCallback(handle);
  }
  const handle = setTimeout(() => run(() => true), 0);
  return () => clearTimeout(handle);
};

export function createRenderedTextIndex(
  options: RenderedTextIndexOptions
): RenderedTextIndex {
  const maxRows = options.maxRows ?? DEFAULT_MAX_ROWS;
  const maxChars = options.maxChars ?? DEFAULT_MAX_CHARS;
  // Insertion order is recency: a row read again moves to the end.
  const entries = new Map<string, Entry>();
  let chars = 0;
  let reads = 0;
  let readMs = 0;
  const [version, setVersion] = createSignal(0);

  const store = (key: string, entry: Entry) => {
    const previous = entries.get(key);
    const same =
      previous?.text === entry.text && previous.revision === entry.revision;
    // A row read again is the most recent, changed or not.
    if (previous) {
      chars -= previous.text.length;
      entries.delete(key);
    }
    entries.set(key, entry);
    chars += entry.text.length;
    while (entries.size > maxRows || (chars > maxChars && entries.size > 1)) {
      const oldest = entries.keys().next().value;
      if (oldest === undefined) break;
      chars -= entries.get(oldest)?.text.length ?? 0;
      entries.delete(oldest);
    }
    return !same;
  };

  /** Reads one row: the text of every element rendering it, in order. */
  const read = (root: HTMLElement, key: string) => {
    const elements = root.querySelectorAll(rowSelector(key));
    if (elements.length === 0) return false;
    reads++;
    let revision: string | undefined;
    const parts: string[] = [];
    for (const element of elements) {
      revision ??= element.getAttribute(REVISION_ATTRIBUTE) ?? undefined;
      if (insideItsRow(element, key)) continue;
      parts.push(renderedText(element, otherRow(key)));
    }
    return store(key, { revision, text: parts.join('\u0000') });
  };

  createEffect(() => {
    const root = options.root();
    if (!root || !options.enabled()) return;
    const queued = new Set<string>();
    let cancel: (() => void) | undefined;
    const drain = () => {
      cancel = idle((hasTime) => {
        cancel = undefined;
        const started = performance.now();
        let changed = false;
        for (const key of queued) {
          queued.delete(key);
          if (read(root, key)) changed = true;
          if (performance.now() - started > CHUNK_BUDGET_MS || !hasTime())
            break;
        }
        readMs += performance.now() - started;
        // What the index holds, for the large-channel suite to measure.
        if (import.meta.env.DEV)
          root.dataset.findIndex = JSON.stringify({
            rows: entries.size,
            chars,
            reads,
            readMs: Math.round(readMs * 10) / 10,
          });
        if (changed) setVersion((n) => n + 1);
        if (queued.size > 0) drain();
      });
    };
    const enqueue = (rows: Iterable<Element>) => {
      for (const row of rows) {
        const key = keyOf(row);
        if (key !== null) queued.add(key);
      }
      if (queued.size > 0 && !cancel) drain();
    };
    enqueue(root.querySelectorAll(ROW_SELECTOR));
    const observer = new MutationObserver((mutations) => {
      const rows = new Set<Element>();
      for (const mutation of mutations) {
        // A change reads the row it's in; the list's own children changing
        // reads only the rows that arrived, not every row still there.
        rowOf(mutation.target, rows);
        for (const node of mutation.addedNodes) rowsAdded(node, rows);
      }
      enqueue(rows);
    });
    observer.observe(root, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: [REVISION_ATTRIBUTE],
    });
    onCleanup(() => {
      observer.disconnect();
      cancel?.();
    });
  });

  return {
    textOf: (key, revision) => {
      const entry = entries.get(key);
      if (!entry) return undefined;
      if (revision !== undefined && entry.revision !== revision)
        return undefined;
      return entry.text;
    },
    version,
    targets: function* (root) {
      for (const element of root.querySelectorAll(ROW_SELECTOR)) {
        const key = keyOf(element);
        if (key !== null && !insideItsRow(element, key))
          yield { key, element, skip: otherRow(key) };
      }
    },
    stats: () => ({ rows: entries.size, chars, reads, readMs }),
  };
}
