/**
 * Which mounted readers of each query operation (by urql operation key) sit
 * in a parked desktop tab (`usePaneLive`). The exchange defers cache rereads
 * of an operation every reader of which is parked, and rereads it once when a
 * reader shows. An operation with any live reader, or none registered (read
 * outside a pane, or not through `createBaseQuery`), rereads as before.
 *
 * Module state: urql shares one operation between the readers of a key, and
 * the exchange sees only the operation, so readers register here.
 */

type Reader = () => boolean;

const readers = new Map<number, Set<Reader>>();
const shownListeners = new Set<() => void>();
let shownQueued = false;

/** Registers `live` as a reader of operation `key`; returns the release. */
export function registerQueryReader(key: number, live: Reader): () => void {
  let set = readers.get(key);
  if (!set) {
    set = new Set();
    readers.set(key, set);
  }
  // One entry per registration: readers in one pane (or outside any) share
  // one `live` function, and one leaving must not drop the others.
  const entry: Reader = () => live();
  set.add(entry);
  const added = set;
  return () => {
    added.delete(entry);
    if (added.size === 0 && readers.get(key) === added) readers.delete(key);
    // A parked reader leaving may leave only live ones.
    queryReadersShown();
  };
}

/** Whether operation `key` has readers and every one of them is parked. */
export function queryReadersParked(key: number): boolean {
  const set = readers.get(key);
  if (!set || set.size === 0) return false;
  for (const live of set) if (live()) return false;
  return true;
}

/** A reader became live: deferred rereads it owns may run. Coalesced per task. */
export function queryReadersShown(): void {
  if (shownQueued || shownListeners.size === 0) return;
  shownQueued = true;
  queueMicrotask(() => {
    shownQueued = false;
    // A listener may unsubscribe and subscribe again while it runs (a queue
    // that re-defers a query still parked): iterate a snapshot, or a Set
    // revisits the re-added listener forever.
    for (const listener of [...shownListeners]) listener();
  });
}

/** Runs `listener` after readers show; returns the unsubscribe. */
export function onQueryReadersShown(listener: () => void): () => void {
  shownListeners.add(listener);
  return () => shownListeners.delete(listener);
}
