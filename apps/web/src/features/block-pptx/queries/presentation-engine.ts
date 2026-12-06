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
  upgradeCollab,
} from '@core/pptx-engine/client';
import type { RenderTrace } from '@core/pptx-engine/telemetry';
import type {
  CellRef,
  CollabChange,
  CollabEntries,
  CollabFormat,
  EditResult,
  FindOptions,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { TextDrift } from '@macro-inc/collaboration/office/text-drift';
import type { Span } from '@macro-inc/observability';
import { type LoroDoc, UndoManager } from 'loro-crdt';
import type {
  EditOutcome,
  HistoryState,
  PresentationEngine,
  StoredPresentation,
} from '../context/pptx-editor-context';
import {
  changeId,
  changeValue,
  collectTouched,
  configurePresentationText,
  currentChanges,
  emptyTouched,
  isTextChange,
  LOCAL_EDIT_ORIGIN,
  mergeTouched,
  PPTX_CONTAINERS,
  presentationFormat,
  readEntries,
  removal,
  type Touched,
  writeEntryChanges,
} from '../core/collab-entries';
import {
  FILE_VERSION_ORIGIN,
  recordStoredVersion,
  storedVersion,
} from '../core/stored-version';

/** Commit origin of changes brought in from a newer stored version. */
const IMPORT_ORIGIN = 'pptx-import';

/** Commit origin of the batch that moves a room to the newest layout. */
const UPGRADE_ORIGIN = 'pptx-upgrade';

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

/**
 * Every shared-map entry of a presentation file in the layout `format`
 * names (bytes are transferred).
 */
async function fileEntries(
  bytes: ArrayBuffer,
  format: CollabFormat
): Promise<CollabChange[]> {
  const key = newKey();
  try {
    await openPresentation(key, bytes);
    return await enableCollab(key, peerSeed(), format);
  } finally {
    closePresentation(key);
  }
}

/**
 * The shared maps of a new collaborative presentation, from a stored
 * version, which they are then known to hold, in the layout `format` names.
 */
export async function buildPresentationSeed(
  stored: StoredPresentation,
  createDoc: () => LoroDoc,
  format: CollabFormat = 1
): Promise<Uint8Array> {
  const doc = createDoc();
  writeEntryChanges(doc, await fileEntries(stored.bytes, format), 'pptx-seed');
  recordStoredVersion(doc, stored.version);
  return doc.export({ mode: 'snapshot' });
}

/**
 * The entry changes that carry the difference between two versions of a
 * file (an edit made to the stored file elsewhere) into the shared maps.
 */
async function fileDelta(
  base: ArrayBuffer,
  next: ArrayBuffer,
  format: CollabFormat
): Promise<CollabChange[]> {
  const index = (changes: CollabChange[]) =>
    new Map(changes.map((c) => [changeId(c), c]));
  const before = index(await fileEntries(base, format));
  const after = index(await fileEntries(next, format));
  const delta: CollabChange[] = [];
  for (const [id, change] of after) {
    const old = before.get(id);
    if (!old || changeValue(old) !== changeValue(change)) delta.push(change);
  }
  for (const [id, change] of before)
    if (!after.has(id)) delta.push(removal(change));
  return delta;
}

/** The layout a shared document is in (format 1 until it says otherwise). */
const roomFormat = (doc: LoroDoc): CollabFormat =>
  presentationFormat(doc) === 2 ? 2 : 1;

export interface CollaborativeEngineOptions {
  /** The latest stored version, as this editor opened it. */
  stored: StoredPresentation;
  /** Downloads one stored version (the base of changes made elsewhere). */
  fetchVersion: (version: number) => Promise<ArrayBuffer>;
  /** Reports a failure to bring in changes made elsewhere while opening. */
  onCatchUpFailed?: (error: unknown) => void;
  /**
   * Resolves with whether to move a format-1 room to format 2, asked once
   * after open (the editor works meanwhile): only by an editor alone in the
   * room, so nobody is writing format 1 into it as it moves, and nobody
   * else upgrades at once. A version that reads format 1 only and arrives
   * later refuses the room.
   */
  upgrade?: () => Promise<boolean>;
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
    excludeOriginPrefixes: [FILE_VERSION_ORIGIN, IMPORT_ORIGIN, UPGRADE_ORIGIN],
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
  /** What changed in the document since it was last given to the engine. */
  let pending: Touched = emptyTouched();
  /**
   * Shared-text changes from elsewhere, so a local edit made while they
   * arrive is rebased past them.
   */
  const drift = new TextDrift();
  /** Shared texts replaced whole while a local edit runs, else null. */
  let replacedInFlight: Set<string> | null = null;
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
   * Gives the engine the document's current values of everything changed
   * since the last call (shared texts whole, so it needs no deltas).
   */
  async function flushPending(): Promise<EditResult | null> {
    // The engine gets the texts whole: the deltas that led there are moot.
    drift.take();
    if ((pending.entries.size === 0 && pending.texts.size === 0) || closed)
      return null;
    const sent = pending;
    pending = emptyTouched();
    try {
      return await applyCollabChanges(key, currentChanges(doc, sent));
    } catch (error) {
      // Keep them for the next flush, with anything queued since.
      mergeTouched(pending, sent);
      throw error;
    }
  }

  configurePresentationText(doc);
  const unsubscribe = doc.subscribe((batch) => {
    // The engine made these itself.
    if (
      batch.by === 'local' &&
      (batch.origin === LOCAL_EDIT_ORIGIN || batch.origin === UPGRADE_ORIGIN)
    )
      return;
    const touched = emptyTouched();
    collectTouched(batch.events, touched);
    if (touched.entries.size === 0 && touched.texts.size === 0) return;
    mergeTouched(pending, touched);
    drift.remote(touched.deltas);
    for (const text of touched.replaced) replacedInFlight?.add(text);
    // Undo and redo flush their own changes and report the result.
    if (capturing) return;
    flushSoon();
  });

  /** Gives the engine what is pending once the calls before have run. */
  function flushSoon() {
    fireAndForget(
      serial(async () => {
        const result = await flushPending();
        if (result) notify(result);
      }),
      'pptx-collab'
    );
  }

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
      const delta = await fileDelta(
        base,
        latest.bytes.slice(0),
        roomFormat(doc)
      );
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

  /**
   * Rewrites the room in format 2 in one commit: the format, every slide
   * text as a shared text, and the shapes with placeholders. Must run
   * inside `serial`.
   */
  async function upgrade() {
    // The engine upgrades the maps as it has them: everything first.
    do {
      const earlier = await flushPending();
      if (earlier) notify(earlier);
    } while (!closed && (pending.entries.size > 0 || pending.texts.size > 0));
    // Someone else moved it meanwhile; the engine follows them.
    if (closed || roomFormat(doc) !== 1) return;
    const changes = await upgradeCollab(key);
    // Another peer's upgrade landed while the engine rewrote the maps: keep
    // theirs (their texts may already hold typing), and the engine gets it.
    if (closed || roomFormat(doc) !== 1) return;
    // Format-1 writes from others that landed meanwhile are kept over the
    // rewrite: they read as written (a shape with its text inside), and the
    // next edit of that shape shares its text again.
    const landed = [...pending.entries.values()].map(
      ({ container, key: entry }) => {
        const value = doc.getMap(container).get(entry);
        return {
          container,
          key: entry,
          value: typeof value === 'string' ? value : null,
        };
      }
    );
    try {
      writeEntryChanges(doc, changes, UPGRADE_ORIGIN);
      if (landed.length) writeEntryChanges(doc, landed, UPGRADE_ORIGIN);
    } catch (error) {
      // What was written is committed: the engine gets the document's values
      // of everything the rewrite touched.
      for (const change of changes) markPending(change);
      throw error;
    }
  }

  /** Upgrades once `turn` says this editor is the one to. */
  async function upgradeWhenTurn(turn: () => Promise<boolean>) {
    if (!(await turn()) || closed || roomFormat(doc) !== 1) return;
    try {
      await serial(upgrade);
    } catch (error) {
      // The engine catches up with what the document holds.
      flushSoon();
      throw error;
    }
  }

  /** Marks a change's entry or text as owed to the engine. */
  function markPending(change: CollabChange) {
    if (isTextChange(change)) pending.texts.add(change.text);
    else
      pending.entries.set(changeId(change), {
        container: change.container,
        key: change.key,
      });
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
  if (roomFormat(doc) === 1 && options.upgrade)
    fireAndForget(upgradeWhenTurn(options.upgrade), 'pptx-collab');

  return {
    ...readers(key),
    apply: (ops, group) =>
      serial(async () => {
        // Remote changes queued before this edit reach the engine first,
        // and any arriving while those are applied: the edit is made against
        // the document as it is. From the last check on nothing runs in
        // between until changes arriving are caught as in flight.
        do {
          const earlier = await flushPending();
          if (earlier) notify(earlier);
        } while (
          !closed &&
          (pending.entries.size > 0 || pending.texts.size > 0)
        );
        if (group !== openGroup) {
          closeGroup();
          if (group !== undefined) {
            undo.groupStart();
            openGroup = group;
          }
        }
        drift.begin();
        const replaced = new Set<string>();
        replacedInFlight = replaced;
        let outcome: Awaited<ReturnType<typeof applyEdits>>;
        try {
          outcome = await applyEdits(key, ops, group);
        } catch (error) {
          drift.abort();
          throw error;
        } finally {
          replacedInFlight = null;
        }
        // Other people's typing that reached the document while the engine
        // ran: this edit's deltas are rebased past it. Those texts are
        // pending, so the engine gets them whole (merged) next. An edit to
        // a text replaced meanwhile (or one that no longer fits) is dropped,
        // and the engine gets that text again.
        const seen = drift.finish();
        if (outcome.changes?.length)
          writeEntryChanges(doc, outcome.changes, LOCAL_EDIT_ORIGIN, {
            adjust: (text, delta) =>
              replaced.has(text)
                ? null
                : TextDrift.rebase(delta, seen.get(text)),
            onUnwritten: (text) => {
              pending.texts.add(text);
              // After this edit (the queue runs in order).
              flushSoon();
            },
          });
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
