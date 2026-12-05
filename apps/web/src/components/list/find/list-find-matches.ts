/**
 * One match of a list find: a row's key, and for a grouped list the group the
 * row sits in, which says which group to page to reach it.
 */
export type ListFindHit = {
  key: string;
  group?: string;
};

/** Where a list find's full match set came from. */
export type ListFindSource = 'local' | 'server';

/**
 * What a find has read of the list's own query so far: its matches in list
 * order, page by page as the person steps toward the end of them.
 */
export type ListFindSnapshot = {
  /** Every match read so far, in list order. */
  hits: readonly ListFindHit[];
  /** More pages of matches follow; the next step near the end reads one. */
  hasMore: boolean;
  /** The exact number of matches, where the source gives it cheaply. */
  total?: number;
  source: ListFindSource;
  /**
   * Kinds of row the read could not match beyond the loaded rows (no text
   * predicate), whose matches come from the loaded rows only.
   */
  loadedOnlyKinds: readonly string[];
};

/**
 * The pages of one term over one list query. A find reads its first page as
 * the typing settles and each later page only because the person stepped
 * near the end of the matches it has; nothing reads ahead on its own.
 */
export type ListFindPager = {
  /** What the pager has read so far, without a request. */
  snapshot: () => ListFindSnapshot | undefined;
  /**
   * Reads the next page (the first when none has been read yet). Undefined
   * when the list can't be read beyond its loaded rows for this term. An
   * aborted read changes nothing, so the page can be asked for again.
   */
  next: (signal: AbortSignal) => Promise<ListFindSnapshot | undefined>;
};

/** The text a find looks for, or undefined for none. */
export function findTerm(query: string): string | undefined {
  const term = query.trim();
  return term ? term.toLocaleLowerCase() : undefined;
}

/** Whether shown text contains a find term (already lower-cased). */
export function textMatchesTerm(text: string, term: string): boolean {
  return text.toLocaleLowerCase().includes(term);
}

/**
 * Every match in list order: the loaded rows' matches merged with the full
 * set read in the background.
 *
 * The loaded rows are what the list shows, so they keep their order; a hit
 * from the background read sits after the loaded match it follows in that
 * read, and a hit past every loaded match (a row below the loaded pages)
 * follows them. A loaded match the read missed (a kind it cannot match, or a
 * row written since) keeps its place among the loaded ones.
 */
export function mergeFindHits(
  loaded: readonly ListFindHit[],
  hydrated: readonly ListFindHit[] | undefined
): ListFindHit[] {
  if (!hydrated) return [...loaded];

  const loadedIndex = new Map(loaded.map((hit, index) => [hit.key, index]));
  const merged: ListFindHit[] = [];
  const emitted = new Set<string>();
  let next = 0;

  // Emits the loaded matches up to (not including) `end`, in their order.
  const flushLoaded = (end: number) => {
    for (; next < end; next += 1) {
      const hit = loaded[next];
      if (emitted.has(hit.key)) continue;
      emitted.add(hit.key);
      merged.push(hit);
    }
  };

  for (const hit of hydrated) {
    if (emitted.has(hit.key)) continue;
    const index = loadedIndex.get(hit.key);
    if (index !== undefined) {
      flushLoaded(index + 1);
      continue;
    }
    emitted.add(hit.key);
    merged.push(hit);
  }

  flushLoaded(loaded.length);
  return merged;
}

/**
 * The ranges of a term (lower-cased) in an element's text, one per occurrence
 * inside a text node. A match never spans two text nodes: a row's title and
 * its secondary fields are separate nodes, and a phrase across them is not
 * one piece of shown text.
 */
export function termRanges(root: Element, term: string): Range[] {
  const ranges: Range[] = [];
  const walker = root.ownerDocument.createTreeWalker(
    root,
    NodeFilter.SHOW_TEXT
  );

  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent?.toLocaleLowerCase() ?? '';
    let from = text.indexOf(term);
    while (from !== -1) {
      const range = root.ownerDocument.createRange();
      range.setStart(node, from);
      range.setEnd(node, from + term.length);
      ranges.push(range);
      from = text.indexOf(term, from + term.length);
    }
  }

  return ranges;
}
