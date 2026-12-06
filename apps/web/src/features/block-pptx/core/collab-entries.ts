/**
 * A presentation's shared maps on a Loro document (the layout is defined by
 * `pptx_engine::collab`): flat string maps whose entries are parts, shapes,
 * relationships, content types, and slide positions. Peers merge edits to
 * different entries; concurrent writes to one entry resolve last-writer-wins.
 *
 * In format 2 the text bodies of slide shapes are rich texts in `pptxText`
 * (one map per text: `raw`, `hash`, `tag`, `head`, and the text `t`), so
 * people typing in one text box merge character by character.
 */

import type {
  CollabChange,
  CollabEntries,
  EntryChange,
  TextChange,
  TextDeltaOp,
  TextEntry,
} from '@core/pptx-engine/types';
import {
  type LoroDoc,
  type LoroEvent,
  type LoroEventBatch,
  LoroMap,
  LoroText,
} from 'loro-crdt';

/** The Loro root maps of string entries that hold a collaborative presentation. */
export const PPTX_CONTAINERS = [
  'pptxMeta',
  'pptxParts',
  'pptxTypes',
  'pptxRels',
  'pptxSlides',
  'pptxSlideOrder',
  'pptxShapes',
  'pptxShapeOrder',
] as const;

/** The Loro root map of shared texts (format 2). */
export const PPTX_TEXT = 'pptxText';

/** The newest entry layout this app reads (and writes when asked to). */
export const PPTX_FORMAT_VERSION = 2;

/** Commit origin of edits this peer made; its own events are not re-applied. */
export const LOCAL_EDIT_ORIGIN = 'pptx-edit';

const containerSet: ReadonlySet<string> = new Set(PPTX_CONTAINERS);

/** The rich text of a shared text's map. */
const TEXT_KEY = 't';

/**
 * Marks never grow onto text typed next to them: the engine gives every
 * character it inserts its attributes.
 */
export function configurePresentationText(doc: LoroDoc): void {
  doc.configDefaultTextStyle({ expand: 'none' });
}

/**
 * The layout version the document was written with, once seeded. A value
 * that isn't a plain whole number reads as newer than any version (as the
 * engine reads it), so it is never misread.
 */
export function presentationFormat(doc: LoroDoc): number | undefined {
  const value = doc.getMap('pptxMeta').get('format');
  if (value === undefined) return undefined;
  const text = typeof value === 'string' ? value.trim() : String(value);
  return /^\d+$/.test(text) ? Number(text) : Number.POSITIVE_INFINITY;
}

export function isTextChange(change: CollabChange): change is TextChange {
  return 'op' in change;
}

const field = (map: LoroMap, key: string) => {
  const value = map.get(key);
  return typeof value === 'string' ? value : '';
};

/** One shared text as it is now, or null when there is none. */
export function readTextEntry(doc: LoroDoc, key: string): TextEntry | null {
  const map = doc.getMap(PPTX_TEXT).get(key);
  if (!(map instanceof LoroMap)) return null;
  const text = map.get(TEXT_KEY);
  return {
    raw: field(map, 'raw'),
    hash: field(map, 'hash'),
    tag: field(map, 'tag'),
    head: field(map, 'head'),
    text: text instanceof LoroText ? (text.toDelta() as TextDeltaOp[]) : [],
  };
}

/** Every entry of the shared maps, shared texts included. */
export function readEntries(doc: LoroDoc): CollabEntries {
  const entries: CollabEntries = {};
  for (const name of PPTX_CONTAINERS) {
    const map = doc.getMap(name);
    const values: Record<string, string> = {};
    for (const key of map.keys()) {
      const value = map.get(key);
      if (typeof value === 'string') values[key] = value;
    }
    entries[name] = values;
  }
  const texts: Record<string, TextEntry> = {};
  for (const key of doc.getMap(PPTX_TEXT).keys()) {
    const entry = readTextEntry(doc, key);
    if (entry) texts[key] = entry;
  }
  if (Object.keys(texts).length > 0) entries.pptxText = texts;
  return entries;
}

function writeText(doc: LoroDoc, key: string, entry: TextEntry) {
  const map = doc.getMap(PPTX_TEXT).setContainer(key, new LoroMap());
  map.set('raw', entry.raw);
  map.set('hash', entry.hash);
  map.set('tag', entry.tag);
  map.set('head', entry.head);
  const text = map.setContainer(TEXT_KEY, new LoroText());
  if (entry.text.length) text.applyDelta(entry.text);
}

export interface WriteOptions {
  /**
   * Rewrites a text delta the engine made against an older version of that
   * text; `null` drops the edit (the text it was made in was replaced).
   */
  adjust?: (key: string, delta: TextDeltaOp[]) => TextDeltaOp[] | null;
  /**
   * A text edit that could not be written as made (dropped, or not fitting
   * the text): the engine's copy of that text needs the shared one again.
   */
  onUnwritten?: (key: string) => void;
}

/** Writes changes in one commit tagged with `origin`. */
export function writeEntryChanges(
  doc: LoroDoc,
  changes: readonly CollabChange[],
  origin = LOCAL_EDIT_ORIGIN,
  options: WriteOptions = {}
): void {
  if (changes.length === 0) return;
  configurePresentationText(doc);
  try {
    for (const change of changes) {
      if (isTextChange(change)) {
        writeTextChange(doc, change, options);
        continue;
      }
      if (!containerSet.has(change.container)) continue;
      const map = doc.getMap(change.container);
      if (change.value === undefined || change.value === null)
        map.delete(change.key);
      else map.set(change.key, change.value);
    }
  } finally {
    // What was written is committed under its own origin, whatever failed.
    doc.commit({ origin });
  }
}

function writeTextChange(
  doc: LoroDoc,
  change: TextChange,
  { adjust = (_, d) => d, onUnwritten }: WriteOptions
) {
  const texts = doc.getMap(PPTX_TEXT);
  if (change.op === 'delete') {
    texts.delete(change.text);
    return;
  }
  if (change.op === 'set') {
    writeText(doc, change.text, change.entry);
    return;
  }
  const map = texts.get(change.text);
  // Deleted by another peer meanwhile: the edit goes with it.
  if (!(map instanceof LoroMap)) return;
  const delta = adjust(change.text, change.delta ?? []);
  if (delta === null) {
    onUnwritten?.(change.text);
    return;
  }
  if (change.head !== undefined) map.set('head', change.head);
  if (delta.length === 0) return;
  let text = map.get(TEXT_KEY);
  if (!(text instanceof LoroText))
    text = map.setContainer(TEXT_KEY, new LoroText());
  try {
    (text as LoroText).applyDelta(delta);
  } catch {
    // A delta that runs past the text: the shared text stands.
    onUnwritten?.(change.text);
  }
}

const SEPARATOR = '\u0000';

/** What changed in the shared maps, by event path. */
export interface Touched {
  /** String-map entries, by `container\u0000key`. */
  entries: Map<string, { container: string; key: string }>;
  /** Keys of shared texts added, removed, or changed. */
  texts: Set<string>;
  /** Keys of shared texts added, replaced whole, or removed. */
  replaced: Set<string>;
  /** Text deltas per shared text, in order (UTF-16 counts). */
  deltas: Map<string, TextDeltaOp[][]>;
}

export function emptyTouched(): Touched {
  return {
    entries: new Map(),
    texts: new Set(),
    replaced: new Set(),
    deltas: new Map(),
  };
}

/** Notes the entries and texts a batch of events changed. */
export function collectTouched(
  events: ReadonlyArray<Pick<LoroEvent, 'path' | 'diff'>>,
  into: Touched
): void {
  for (const event of events) {
    const [root, key, sub] = event.path;
    const diff = event.diff;
    if (root === PPTX_TEXT) {
      if (key === undefined) {
        if (diff.type === 'map')
          for (const k of Object.keys(diff.updated)) {
            into.texts.add(k);
            into.replaced.add(k);
          }
        continue;
      }
      const id = String(key);
      into.texts.add(id);
      if (sub === TEXT_KEY && diff.type === 'text') {
        const list = into.deltas.get(id) ?? [];
        list.push(diff.diff as TextDeltaOp[]);
        into.deltas.set(id, list);
      }
      continue;
    }
    if (
      typeof root !== 'string' ||
      !containerSet.has(root) ||
      key !== undefined ||
      diff.type !== 'map'
    )
      continue;
    for (const k of Object.keys(diff.updated))
      into.entries.set(`${root}${SEPARATOR}${k}`, { container: root, key: k });
  }
}

/** Adds what `from` touched to `into`. */
export function mergeTouched(into: Touched, from: Touched): void {
  for (const [id, entry] of from.entries) into.entries.set(id, entry);
  for (const key of from.texts) into.texts.add(key);
}

/**
 * The changes that give the engine the current values of what was touched:
 * entries as they are now, and shared texts whole (or deleted). Values are
 * read now, not from the events: a local edit written after a remote event
 * must win in the engine as it does in the document.
 */
export function currentChanges(doc: LoroDoc, touched: Touched): CollabChange[] {
  const changes: CollabChange[] = [];
  for (const { container, key } of touched.entries.values()) {
    const value = doc.getMap(container).get(key);
    changes.push({
      container,
      key,
      value: typeof value === 'string' ? value : null,
    });
  }
  for (const key of touched.texts) {
    const entry = readTextEntry(doc, key);
    changes.push(
      entry ? { text: key, op: 'set', entry } : { text: key, op: 'delete' }
    );
  }
  return changes;
}

/** The entry changes a Loro event batch carries for the presentation maps. */
export function changesFromEvent(
  doc: LoroDoc,
  batch: LoroEventBatch
): CollabChange[] {
  const touched = emptyTouched();
  collectTouched(batch.events, touched);
  return currentChanges(doc, touched);
}

/** A change's identity: its container and key. */
export function changeId(change: CollabChange): string {
  return isTextChange(change)
    ? `${PPTX_TEXT}${SEPARATOR}${change.text}`
    : `${change.container}${SEPARATOR}${change.key}`;
}

/** The value a whole-state change sets, for comparing two states. */
export function changeValue(change: CollabChange): string | null {
  if (!isTextChange(change)) return change.value ?? null;
  return change.op === 'set' ? JSON.stringify(change.entry) : null;
}

/** The change that removes what `change` set. */
export function removal(change: CollabChange): CollabChange {
  return isTextChange(change)
    ? { text: change.text, op: 'delete' }
    : ({
        container: change.container,
        key: change.key,
        value: null,
      } satisfies EntryChange);
}
