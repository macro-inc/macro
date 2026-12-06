/**
 * The worker-backed `PresentationEngine`: the Rust engine compiled to wasm,
 * running in the shared PPTX worker (`@core/pptx-engine/client`).
 */

import {
  applyCollabChanges,
  applyEdits,
  breakEditGroup,
  closePresentation,
  copyShapes,
  copySlides,
  enableCollab,
  findText,
  getEmbeddedBytes,
  getEmbeddedFontData,
  getFontFamilies,
  getFontResolution,
  getFontSubstitutes,
  getGeometryPaths,
  getLinkRegions,
  getMediaBytes,
  getOutline,
  getPresetPaths,
  getSlideOutline,
  getSmartArtCatalog,
  getSmartArtPreviews,
  getTextCharacters,
  getTextLayout,
  openPresentation,
  openPresentationEntries,
  redoEdit,
  registerFont,
  renderEquation,
  renderSlide,
  renderSlideLayer,
  renderSlideSpan,
  savePresentation,
  undoEdit,
} from '@core/pptx-engine/client';
import type { RenderTrace } from '@core/pptx-engine/telemetry';
import type {
  CellRef,
  CollabEntries,
  EditResult,
  EntryChange,
  FindOptions,
} from '@core/pptx-engine/types';
import type { Span } from '@macro-inc/observability';
import { type LoroDoc, UndoManager } from 'loro-crdt';
import type {
  EditOutcome,
  HistoryState,
  PresentationEngine,
  StoredPresentation,
} from '../context/pptx-editor-context';
import {
  changesFromEvent,
  LOCAL_EDIT_ORIGIN,
  PPTX_CONTAINERS,
  readEntries,
  writeEntryChanges,
} from '../core/collab-entries';
import {
  FILE_VERSION_ORIGIN,
  recordStoredVersion,
  storedVersion,
} from '../core/stored-version';

/** Commit origin of changes brought in from a newer stored version. */
const IMPORT_ORIGIN = 'pptx-import';

/** Times catch-up starts again because another peer brought a version in first. */
const CATCH_UP_ATTEMPTS = 3;

let nextKey = 0;

const newKey = () => `pptx-${Date.now().toString(36)}-${nextKey++}`;

/** A random seed for this peer's new part names and ids (53 bits). */
const peerSeed = () => Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);

function readers(key: string) {
  return {
    outline: () => getOutline(key),
    slideOutline: (index: number) => getSlideOutline(key, index),
    render: (index: number, width: number, trace?: RenderTrace) =>
      renderSlide(key, index, width, trace),
    renderLayer: (
      index: number,
      width: number,
      mode: 'without' | 'only',
      shape: number,
      trace?: RenderTrace
    ) => renderSlideLayer(key, index, width, mode, shape, trace),
    renderSpan: (
      index: number,
      width: number,
      start: number,
      end: number,
      backdrop: boolean,
      trace?: RenderTrace
    ) => renderSlideSpan(key, index, width, start, end, backdrop, trace),
    textLayout: (index: number, shape: number, cell?: CellRef) =>
      getTextLayout(key, index, shape, cell),
    linkRegions: (index: number) => getLinkRegions(key, index),
    geometryPaths: (index: number, shape: number) =>
      getGeometryPaths(key, index, shape),
    mediaBytes: (part: string) => getMediaBytes(key, part),
    embeddedBytes: (part: string) => getEmbeddedBytes(key, part),
    presetPaths: getPresetPaths,
    renderEquation,
    smartArtPreviews: getSmartArtPreviews,
    smartArtCatalog: getSmartArtCatalog,
    save: () => savePresentation(key),
    close: () => closePresentation(key),
    copyShapes: (index: number, shapes: number[]) =>
      copyShapes(key, index, shapes),
    copySlides: (slides: number[]) => copySlides(key, slides),
    findText: (query: string, options?: FindOptions) =>
      findText(key, query, options),
    fonts: {
      families: () => getFontFamilies(key),
      embeddedData: (family: string) => getEmbeddedFontData(key, family),
      characters: () => getTextCharacters(key),
      resolve: (families: string[]) => getFontResolution(key, families),
      substitutes: getFontSubstitutes,
      register: registerFont,
    },
  };
}

/**
 * Opens `bytes` (transferred to the worker) and returns the engine for it,
 * tracing the open under `parent`. Rejects when the file is not a readable
 * presentation.
 */
export async function openWorkerPresentation(
  bytes: ArrayBuffer,
  parent?: Span
): Promise<PresentationEngine> {
  const key = newKey();
  await openPresentation(key, bytes, parent);
  return {
    ...readers(key),
    apply: (ops, group) => applyEdits(key, ops, group),
    breakGroup: () => breakEditGroup(key),
    undo: () => undoEdit(key),
    redo: () => redoEdit(key),
    reopen: async (next) => {
      await openPresentation(key, next.bytes);
    },
  };
}

/** Every shared-map entry of a presentation file (bytes are transferred). */
async function fileEntries(bytes: ArrayBuffer): Promise<EntryChange[]> {
  const key = newKey();
  try {
    await openPresentation(key, bytes);
    return await enableCollab(key, peerSeed());
  } finally {
    closePresentation(key);
  }
}

/**
 * The shared maps of a new collaborative presentation, from a stored
 * version, which they are then known to hold.
 */
export async function buildPresentationSeed(
  stored: StoredPresentation,
  createDoc: () => LoroDoc
): Promise<Uint8Array> {
  const doc = createDoc();
  writeEntryChanges(doc, await fileEntries(stored.bytes), 'pptx-seed');
  recordStoredVersion(doc, stored.version);
  return doc.export({ mode: 'snapshot' });
}

/**
 * The entry changes that carry the difference between two versions of a
 * file (an edit made to the stored file elsewhere) into the shared maps.
 */
async function fileDelta(
  base: ArrayBuffer,
  next: ArrayBuffer
): Promise<EntryChange[]> {
  const index = (changes: EntryChange[]) =>
    new Map(changes.map((c) => [`${c.container}\u0000${c.key}`, c]));
  const before = index(await fileEntries(base));
  const after = index(await fileEntries(next));
  const delta: EntryChange[] = [];
  for (const [id, change] of after)
    if (before.get(id)?.value !== change.value) delta.push(change);
  for (const [id, change] of before)
    if (!after.has(id))
      delta.push({ container: change.container, key: change.key, value: null });
  return delta;
}

export interface CollaborativeEngineOptions {
  /** The latest stored version, as this editor opened it. */
  stored: StoredPresentation;
  /** Downloads one stored version (the base of changes made elsewhere). */
  fetchVersion: (version: number) => Promise<ArrayBuffer>;
  /** Reports a failure to bring in changes made elsewhere while opening. */
  onCatchUpFailed?: (error: unknown) => void;
  /** The span the engine's open is traced under. */
  parent?: Span;
}

/**
 * A `PresentationEngine` over shared maps on a Loro document. Local edits
 * run in the worker and are written to the document; changes that arrive
 * in the document (other people, undo, redo) are applied to the worker.
 * Undo and redo act on this person's changes only.
 *
 * The stored file is changed outside the shared maps too (AI edits write a
 * new version). The maps record which stored version they hold
 * (`core/stored-version.ts`); opening, `reopen` and a refused save bring the
 * changes of every newer version into them, so nothing stored is lost.
 */
export async function openCollaborativePresentation(
  doc: LoroDoc,
  options: CollaborativeEngineOptions
): Promise<PresentationEngine> {
  const key = newKey();
  // Each undo step carries an id from when it is made, kept as it moves
  // between the undo and redo stacks (a pop is followed by its push).
  let nextStep = 1;
  let poppedStep: number | undefined;
  const undo = new UndoManager(doc, {
    mergeInterval: 0,
    maxUndoSteps: 200,
    // Versions stored elsewhere (an agent's edit) are no one's undo step.
    excludeOriginPrefixes: [FILE_VERSION_ORIGIN, IMPORT_ORIGIN],
    onPush: () => {
      const value = poppedStep ?? nextStep++;
      poppedStep = undefined;
      return { value, cursors: [] };
    },
    onPop: (_isUndo, { value }) => {
      poppedStep = typeof value === 'number' ? value : undefined;
    },
  });
  const stepOf = (value: unknown) =>
    typeof value === 'number' ? value : undefined;
  const remoteListeners = new Set<
    (result: EditResult, history: HistoryState) => void
  >();
  let tail: Promise<unknown> = Promise.resolve();
  let openGroup: string | undefined;
  /** Keys changed in the document since they were last given to the engine. */
  let pending = new Map<string, { container: string; key: string }>();
  let capturing = false;
  let closed = false;

  const history = (): HistoryState => ({
    canUndo: undo.canUndo(),
    canRedo: undo.canRedo(),
    undoStep: stepOf(undo.topUndoValue()),
    redoStep: stepOf(undo.topRedoValue()),
  });

  const notify = (result: EditResult) => {
    for (const listener of remoteListeners) listener(result, history());
  };

  /** Runs worker calls and document writes strictly one after another. */
  function serial<T>(task: () => Promise<T>): Promise<T> {
    const run = tail.then(task, task);
    tail = run.catch(() => {});
    return run;
  }

  /**
   * Gives the engine the document's current values of every key changed
   * since the last call. Values are read now, not from the events: a local
   * edit written after a remote event must win in the engine as it does in
   * the document.
   */
  async function flushPending(): Promise<EditResult | null> {
    if (pending.size === 0 || closed) return null;
    const changes: EntryChange[] = [...pending.values()].map(
      ({ container, key: entry }) => {
        const value = doc.getMap(container).get(entry);
        return {
          container,
          key: entry,
          value: typeof value === 'string' ? value : null,
        };
      }
    );
    const sent = pending;
    pending = new Map();
    try {
      return await applyCollabChanges(key, changes);
    } catch (error) {
      // Keep them for the next flush, behind anything queued since.
      for (const [id, entry] of sent)
        if (!pending.has(id)) pending.set(id, entry);
      throw error;
    }
  }

  const unsubscribe = doc.subscribe((batch) => {
    if (batch.by === 'local' && batch.origin === LOCAL_EDIT_ORIGIN) return;
    const changes = changesFromEvent(doc, batch);
    if (changes.length === 0) return;
    for (const c of changes)
      pending.set(`${c.container}\u0000${c.key}`, {
        container: c.container,
        key: c.key,
      });
    // Undo and redo flush their own changes and report the result.
    if (capturing) return;
    void serial(async () => {
      const result = await flushPending();
      if (result) notify(result);
    }).catch((error: unknown) => {
      console.error('[pptx] remote change could not be applied', error);
    });
  });

  function closeGroup() {
    if (openGroup === undefined) return;
    openGroup = undefined;
    undo.groupEnd();
  }

  async function step(direction: 'undo' | 'redo'): Promise<EditOutcome> {
    return serial(async () => {
      closeGroup();
      // Changes from earlier events go first, so the step applies on top.
      const earlier = await flushPending();
      if (earlier) notify(earlier);
      capturing = true;
      try {
        if (direction === 'undo') undo.undo();
        else undo.redo();
      } finally {
        capturing = false;
        // A step that undid nothing pops without a push; its id is not reused.
        poppedStep = undefined;
      }
      const result = await flushPending();
      return { result, history: history() };
    });
  }

  /**
   * Brings the changes of stored versions newer than the ones the maps hold,
   * up to `latest`, into the maps. Must run inside `serial`.
   */
  async function catchUp(latest: StoredPresentation) {
    for (let attempt = 1; attempt <= CATCH_UP_ATTEMPTS; attempt++) {
      const held = storedVersion(doc);
      // Maps from before versions were recorded hold the version opened.
      if (held === undefined || held >= latest.version) {
        recordStoredVersion(doc, latest.version);
        return;
      }
      const base = await options.fetchVersion(held);
      const delta = await fileDelta(base, latest.bytes.slice(0));
      // Another peer brought a version in meanwhile: this delta's base is
      // stale, and writing it could undo their newer edits.
      if (storedVersion(doc) !== held) continue;
      writeEntryChanges(doc, delta, IMPORT_ORIGIN);
      const result = await flushPending();
      // Recorded only once the engine has the changes, so a failure leaves
      // the version to bring in again.
      recordStoredVersion(doc, latest.version);
      if (result) notify(result);
      return;
    }
    throw new Error('Changes made to this presentation elsewhere kept moving.');
  }

  const entries: CollabEntries = readEntries(doc);
  try {
    await openPresentationEntries(key, entries, peerSeed(), options.parent);
  } catch (error) {
    // Nothing was opened: stop listening (a refused layout, say).
    closed = true;
    unsubscribe();
    undo.free();
    throw error;
  }
  // An AI edit made while nobody had the deck open is in the stored file
  // only: bring it in before anyone edits (and saves) without it.
  await serial(() => catchUp(options.stored)).catch((error: unknown) => {
    options.onCatchUpFailed?.(error);
  });

  return {
    ...readers(key),
    apply: (ops, group) =>
      serial(async () => {
        // Remote changes queued before this edit reach the engine first.
        const earlier = await flushPending();
        if (earlier) notify(earlier);
        if (group !== openGroup) {
          closeGroup();
          if (group !== undefined) {
            undo.groupStart();
            openGroup = group;
          }
        }
        const outcome = await applyEdits(key, ops, group);
        if (outcome.changes?.length)
          writeEntryChanges(doc, outcome.changes, LOCAL_EDIT_ORIGIN);
        return { result: outcome.result, history: history() };
      }),
    breakGroup: () =>
      serial(async () => {
        closeGroup();
        return { result: null, history: history() };
      }),
    undo: () => step('undo'),
    redo: () => step('redo'),
    // A newer stored version (an AI edit, say): bring its changes in.
    reopen: (latest) => serial(() => catchUp(latest)),
    storedVersion: () => storedVersion(doc),
    onRemoteChange: (listener) => {
      remoteListeners.add(listener);
      return () => remoteListeners.delete(listener);
    },
    onSaved: (version) => recordStoredVersion(doc, version),
    collaborative: true,
    close: () => {
      closed = true;
      unsubscribe();
      undo.free();
      remoteListeners.clear();
      closePresentation(key);
    },
  };
}

/** Names of the shared maps, for hosts that inspect the document. */
export const PRESENTATION_CONTAINERS = PPTX_CONTAINERS;
