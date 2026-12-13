/**
 * A presentation's shared maps on a Loro document (the layout is defined by
 * `pptx_engine::collab`): flat string maps whose entries are parts, shapes,
 * relationships, content types, and slide positions. Peers merge edits to
 * different entries; concurrent writes to one entry resolve last-writer-wins.
 *
 * The text bodies of slide shapes are rich texts in `pptxText` (one map per
 * text: `raw`, `hash`, `tag`, `head`, and the text `t`), so people typing in
 * one text box merge character by character.
 *
 * Format 3 keeps binary parts (pictures, media, fonts, embedded packages)
 * out of the document: `opcAssets` maps each part to the JSON descriptor of
 * its bytes in private document-scoped storage, and `pptxParts` holds XML
 * and text parts only. The engine reports a new binary part as a pending
 * `b64:` value; it is uploaded and replaced by its descriptor before anything
 * is written, so base64 never enters the document.
 */

import type {
  CollabChange,
  CollabEntries,
  EntryChange,
  OpcAssetDescriptor,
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
  'opcAssets',
] as const;

/** The Loro root map of binary part descriptors (`OpcAssetDescriptor` JSON). */
export const OPC_ASSETS = 'opcAssets';

/** The map of content types (`default|ext`, `override|part`). */
const PPTX_TYPES = 'pptxTypes';

/** The Loro root map of shared texts. */
export const PPTX_TEXT = 'pptxText';

/**
 * The entry layout this app reads and writes. Older shared presentations are
 * migrated by the server when opened (`openOfficeDocument`).
 */
export const PPTX_FORMAT_VERSION = 3;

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
  // Pending asset bytes are uploaded and replaced by descriptors first
  // (`offloadAssetChanges`); base64 never reaches the shared document.
  for (const change of changes) {
    if (
      !isTextChange(change) &&
      typeof change.value === 'string' &&
      change.value.startsWith(PENDING_ASSET_PREFIX)
    )
      throw new Error(`Binary part ${change.key} was not uploaded.`);
  }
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

// ---- binary parts (opcAssets) ----------------------------------------------

/** The prefix of a pending asset: the bytes of a new binary part, base64. */
export const PENDING_ASSET_PREFIX = 'b64:';

/** An `opcAssets` value as its descriptor; `undefined` when it isn't one. */
export function parseAssetDescriptor(
  raw: unknown
): OpcAssetDescriptor | undefined {
  if (typeof raw !== 'string') return undefined;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (typeof parsed !== 'object' || parsed === null) return undefined;
  const { blob_ref, sha256, content_type, byte_len } = parsed as Record<
    string,
    unknown
  >;
  if (
    typeof blob_ref !== 'string' ||
    typeof sha256 !== 'string' ||
    typeof content_type !== 'string' ||
    typeof byte_len !== 'number'
  )
    return undefined;
  return { blob_ref, sha256, content_type, byte_len };
}

/** The descriptor of a binary part, if `opcAssets` has a valid one. */
export function assetDescriptor(
  doc: LoroDoc,
  part: string
): OpcAssetDescriptor | undefined {
  return parseAssetDescriptor(doc.getMap(OPC_ASSETS).get(part));
}

/**
 * When a binary part's bytes reach the engine: pictures and fonts when the
 * presentation opens (it draws them); video and audio never (they play from
 * an object URL of their own); anything else, such as a chart's workbook,
 * when it is asked for.
 */
export function assetHydration(
  part: string,
  descriptor: OpcAssetDescriptor
): 'open' | 'demand' | 'never' {
  const type = descriptor.content_type.toLowerCase();
  if (type.startsWith('audio/') || type.startsWith('video/')) return 'never';
  if (type.startsWith('image/')) return 'open';
  if (type.includes('font') || part.toLowerCase().startsWith('/ppt/fonts/'))
    return 'open';
  return 'demand';
}

function decodeBase64(encoded: string): Uint8Array {
  const binary = atob(encoded);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** The image type a file's first bytes say, if they say one. */
function sniffImageType(bytes: Uint8Array): string | undefined {
  const starts = (...signature: number[]) =>
    signature.every((byte, i) => bytes[i] === byte);
  if (starts(0x89, 0x50, 0x4e, 0x47)) return 'image/png';
  if (starts(0xff, 0xd8, 0xff)) return 'image/jpeg';
  if (starts(0x47, 0x49, 0x46, 0x38)) return 'image/gif';
  if (
    starts(0x52, 0x49, 0x46, 0x46) &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  )
    return 'image/webp';
  if (starts(0x42, 0x4d)) return 'image/bmp';
  return undefined;
}

/**
 * The content type a new binary part is uploaded as: its content types
 * override, then its extension's default (each from the same batch first,
 * then from the document), then what its bytes say.
 */
export function assetContentType(
  doc: LoroDoc,
  changes: readonly CollabChange[],
  part: string,
  bytes: Uint8Array
): string {
  const dot = part.lastIndexOf('.');
  const ext = dot >= 0 ? part.slice(dot + 1) : '';
  const keys = [`override|${part}`];
  if (ext) keys.push(`default|${ext}`, `default|${ext.toLowerCase()}`);

  const batch = new Map<string, string>();
  for (const change of changes) {
    if (isTextChange(change) || change.container !== PPTX_TYPES) continue;
    if (typeof change.value === 'string' && change.value)
      batch.set(change.key, change.value);
  }
  const types = doc.getMap(PPTX_TYPES);
  for (const key of keys) {
    const value = batch.get(key) ?? types.get(key);
    if (typeof value === 'string' && value) return value;
  }
  return sniffImageType(bytes) ?? 'application/octet-stream';
}

/** Stores a binary part's bytes privately; resolves with its descriptor. */
export type UploadAsset = (
  bytes: Uint8Array,
  contentType: string
) => Promise<OpcAssetDescriptor>;

/**
 * The changes of an engine batch as they are written: every pending asset
 * uploaded and replaced by its descriptor JSON. Rejects when any upload
 * fails; nothing is written then, and the caller puts the engine back.
 * `onUploaded` hears each part's bytes and descriptor (for caching).
 */
export async function offloadAssetChanges(
  doc: LoroDoc,
  changes: readonly CollabChange[],
  upload: UploadAsset,
  onUploaded?: (
    part: string,
    bytes: Uint8Array,
    descriptor: OpcAssetDescriptor
  ) => void
): Promise<CollabChange[]> {
  return Promise.all(
    changes.map(async (change): Promise<CollabChange> => {
      if (
        isTextChange(change) ||
        typeof change.value !== 'string' ||
        !change.value.startsWith(PENDING_ASSET_PREFIX)
      )
        return change;
      if (change.container !== OPC_ASSETS)
        throw new Error(
          `Binary part ${change.key} must be stored in ${OPC_ASSETS}.`
        );
      const bytes = decodeBase64(
        change.value.slice(PENDING_ASSET_PREFIX.length)
      );
      const contentType = assetContentType(doc, changes, change.key, bytes);
      const descriptor = await upload(bytes, contentType);
      onUploaded?.(change.key, bytes, descriptor);
      return {
        container: OPC_ASSETS,
        key: change.key,
        value: JSON.stringify(descriptor),
      };
    })
  );
}

/**
 * What an engine batch touched, so the engine can be given the document's
 * values again when the batch is not written: its entries and texts, and
 * the binary parts among them.
 */
export function touchedByChanges(changes: readonly CollabChange[]): {
  touched: Touched;
  assets: Set<string>;
} {
  const touched = emptyTouched();
  const assets = new Set<string>();
  for (const change of changes) {
    if (isTextChange(change)) {
      touched.texts.add(change.text);
      continue;
    }
    const { container, key } = change;
    touched.entries.set(`${container}${SEPARATOR}${key}`, { container, key });
    if (container === OPC_ASSETS) assets.add(key);
  }
  return { touched, assets };
}
