/**
 * Which stored version of the file a shared presentation holds.
 *
 * Saves store the shared maps as a new document version; AI edits store a
 * version the maps don't have yet. The maps record the highest version they
 * hold, so whoever finds a newer one brings in only the changes since, and a
 * version another peer saved from the maps is never imported again (which
 * could undo newer edits to the same shapes).
 *
 * Each peer writes its own key and the maps hold the highest of them, so
 * concurrent records never overwrite each other's. The map is outside
 * `PPTX_CONTAINERS`: the engine never sees it.
 */

import type { LoroDoc } from 'loro-crdt';

const CONTAINER = 'pptxFile';

/** Commit origin of version records; they are no one's undo step. */
export const FILE_VERSION_ORIGIN = 'pptx-file';

/** The highest stored version the maps hold; `undefined` when unrecorded. */
export function storedVersion(doc: LoroDoc): number | undefined {
  const map = doc.getMap(CONTAINER);
  let highest: number | undefined;
  for (const key of map.keys()) {
    const value = map.get(key);
    if (typeof value === 'number' && (highest === undefined || value > highest))
      highest = value;
  }
  return highest;
}

/** Records that the maps hold stored `version` (and all before it). */
export function recordStoredVersion(doc: LoroDoc, version: number): void {
  const map = doc.getMap(CONTAINER);
  const own = map.get(doc.peerIdStr);
  if (typeof own === 'number' && own >= version) return;
  map.set(doc.peerIdStr, version);
  doc.commit({ origin: FILE_VERSION_ORIGIN });
}
