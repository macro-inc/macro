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
  registerPresentationAsset,
  removePresentationAsset,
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
  CollabChange,
  CollabEntries,
  EditResult,
  FindOptions,
  OpcAssetDescriptor,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { TextDrift } from '@macro-inc/collaboration/office/text-drift';
import type { Span } from '@macro-inc/observability';
import type { OfficeAssetObjectUrl } from '@queries/storage/office-runtime';
import { type LoroDoc, UndoManager } from 'loro-crdt';
import type {
  EditOutcome,
  HistoryState,
  PresentationEngine,
} from '../context/pptx-editor-context';
import {
  assetDescriptor,
  assetHydration,
  collectTouched,
  configurePresentationText,
  currentChanges,
  emptyTouched,
  LOCAL_EDIT_ORIGIN,
  mergeTouched,
  OPC_ASSETS,
  offloadAssetChanges,
  PENDING_ASSET_PREFIX,
  PPTX_CONTAINERS,
  readEntries,
  type Touched,
  touchedByChanges,
  type UploadAsset,
  writeEntryChanges,
} from '../core/collab-entries';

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
  };
}

/** The worker calls a collaborative engine makes to stay in step. */
export interface CollaborativeWorker {
  open: (
    key: string,
    entries: CollabEntries,
    seed: number,
    assets: Record<string, Uint8Array>,
    parent?: Span
  ) => Promise<unknown>;
  apply: typeof applyEdits;
  applyCollab: (
    key: string,
    changes: CollabChange[]
  ) => Promise<EditResult | null>;
  registerAsset: (
    key: string,
    part: string,
    bytes: Uint8Array
  ) => Promise<void>;
  removeAsset: (key: string, part: string) => Promise<void>;
  embeddedBytes: (key: string, part: string) => Promise<Uint8Array>;
  close: (key: string) => void;
}

const sharedWorker: CollaborativeWorker = {
  open: openPresentationEntries,
  apply: applyEdits,
  applyCollab: applyCollabChanges,
  registerAsset: registerPresentationAsset,
  removeAsset: removePresentationAsset,
  embeddedBytes: getEmbeddedBytes,
  close: closePresentation,
};

export interface CollaborativeEngineOptions {
  /** Downloads a binary part's bytes (`opcAssets` descriptor). */
  fetchAsset: (descriptor: OpcAssetDescriptor) => Promise<Uint8Array>;
  /** Stores a new binary part's bytes; resolves with its descriptor. */
  uploadAsset: UploadAsset;
  /** An object URL of a stored part's bytes (clips play from it). */
  assetUrl?: (descriptor: OpcAssetDescriptor) => Promise<OfficeAssetObjectUrl>;
  /** Reports a failure editing goes on after (a picture that didn't load). */
  onError?: (error: unknown) => void;
  /** The span the engine's open is traced under. */
  parent?: Span;
  /** The worker it runs in; the shared PPTX worker unless a test gives one. */
  worker?: CollaborativeWorker;
}

/** What the session hears when binary parts changed: draw everything again. */
const REDRAW: EditResult = {
  created: [],
  changedSlides: [],
  structureChanged: true,
  replaced: 0,
};

const hasPending = (touched: Touched) =>
  touched.entries.size > 0 || touched.texts.size > 0;

/**
 * A `PresentationEngine` over a Format 3 shared presentation on a Loro
 * document. Local edits run in the worker and are written to the document;
 * changes that arrive in the document (other people, undo, redo) are applied
 * to the worker. Undo and redo act on this person's changes only.
 *
 * Binary parts live outside the document (`opcAssets` descriptors). Opening
 * fetches the pictures and fonts the deck draws; a part that can't be fetched
 * is left out and reported, never failing the open. Parts other people add
 * or change are fetched and handed to the worker as they arrive; video and
 * audio never enter the worker. A local edit's new parts are uploaded before
 * its changes are written; when an upload fails nothing is written and the
 * worker is given the document's values again.
 */
export async function openCollaborativePresentation(
  doc: LoroDoc,
  options: CollaborativeEngineOptions
): Promise<PresentationEngine> {
  const worker = options.worker ?? sharedWorker;
  const report = (error: unknown) => options.onError?.(error);
  const key = newKey();
  // Each undo step carries an id from when it is made, kept as it moves
  // between the undo and redo stacks (a pop is followed by its push).
  let nextStep = 1;
  let poppedStep: number | undefined;
  const undo = new UndoManager(doc, {
    mergeInterval: 0,
    maxUndoSteps: 200,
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
  let opened = false;
  let closed = false;
  /** Asset bytes by sha256, fetched or uploaded once each. */
  const assetBytes = new Map<string, Promise<Uint8Array>>();
  /** The sha256 of the bytes the worker holds, by part. */
  const hydrated = new Map<string, string>();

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

  function fetchAsset(descriptor: OpcAssetDescriptor): Promise<Uint8Array> {
    const cached = assetBytes.get(descriptor.sha256);
    if (cached) return cached;
    const fetching = options.fetchAsset(descriptor).catch((error: unknown) => {
      // A failed download is tried again the next time it is needed.
      assetBytes.delete(descriptor.sha256);
      throw error;
    });
    assetBytes.set(descriptor.sha256, fetching);
    return fetching;
  }

  /**
   * Hands the worker a part's bytes once fetched, if the document still
   * names those bytes then. Runs in the queue; the fetch does not hold it.
   */
  function hydrateLater(part: string, descriptor: OpcAssetDescriptor) {
    fetchAsset(descriptor)
      .then((bytes) =>
        serial(async () => {
          if (closed) return;
          if (assetDescriptor(doc, part)?.sha256 !== descriptor.sha256) return;
          await worker.registerAsset(key, part, bytes);
          hydrated.set(part, descriptor.sha256);
          notify(REDRAW);
        })
      )
      .catch(report);
  }

  /**
   * Brings the worker's bytes of `parts` in line with the document: removed
   * parts are dropped; new or changed ones the worker draws (or held before)
   * are fetched. Must run inside `serial`.
   */
  async function syncAssets(parts: Iterable<string>): Promise<boolean> {
    let removed = false;
    for (const part of parts) {
      const descriptor = assetDescriptor(doc, part);
      if (!descriptor) {
        try {
          await worker.removeAsset(key, part);
          hydrated.delete(part);
          removed = true;
        } catch (error) {
          report(error);
        }
        continue;
      }
      if (hydrated.get(part) === descriptor.sha256) continue;
      const wanted =
        assetHydration(part, descriptor) === 'open' || hydrated.has(part);
      if (wanted) hydrateLater(part, descriptor);
    }
    return removed;
  }

  const assetParts = (touched: Touched) =>
    [...touched.entries.values()]
      .filter((entry) => entry.container === OPC_ASSETS)
      .map((entry) => entry.key);

  /**
   * Gives the engine the document's current values of everything changed
   * since the last call (shared texts whole, so it needs no deltas).
   */
  async function flushPending(): Promise<EditResult | null> {
    // The engine gets the texts whole: the deltas that led there are moot.
    drift.take();
    if (!hasPending(pending) || closed) return null;
    const sent = pending;
    pending = emptyTouched();
    let result: EditResult | null;
    try {
      result = await worker.applyCollab(key, currentChanges(doc, sent));
    } catch (error) {
      // Keep them for the next flush, with anything queued since.
      mergeTouched(pending, sent);
      throw error;
    }
    const removed = await syncAssets(assetParts(sent));
    return removed ? { ...(result ?? REDRAW), structureChanged: true } : result;
  }

  /**
   * Puts the worker back to the document's values of what an unwritten
   * batch changed, binary parts included. Must run inside `serial`.
   */
  async function rollback(changes: readonly CollabChange[]) {
    const { touched, assets } = touchedByChanges(changes);
    for (const part of assets) {
      const descriptor = assetDescriptor(doc, part);
      try {
        if (descriptor && assetHydration(part, descriptor) !== 'never') {
          await worker.registerAsset(key, part, await fetchAsset(descriptor));
          hydrated.set(part, descriptor.sha256);
        } else {
          await worker.removeAsset(key, part);
          hydrated.delete(part);
        }
      } catch (error) {
        report(error);
      }
    }
    const result = await worker.applyCollab(key, currentChanges(doc, touched));
    notify(
      assets.size > 0
        ? { ...(result ?? REDRAW), structureChanged: true }
        : (result ?? REDRAW)
    );
  }

  /** A batch's changes with its new binary parts uploaded. */
  function offload(changes: CollabChange[]): Promise<CollabChange[]> {
    const pendingAsset = changes.some(
      (change) =>
        'value' in change &&
        typeof change.value === 'string' &&
        change.value.startsWith(PENDING_ASSET_PREFIX)
    );
    if (!pendingAsset) return Promise.resolve(changes);
    return offloadAssetChanges(
      doc,
      changes,
      options.uploadAsset,
      (part, bytes, descriptor) => {
        assetBytes.set(descriptor.sha256, Promise.resolve(bytes));
        hydrated.set(part, descriptor.sha256);
      }
    );
  }

  configurePresentationText(doc);
  // Subscribed before anything is read: changes arriving while the assets
  // download are kept and given to the engine once it is open.
  const unsubscribe = doc.subscribe((batch) => {
    if (batch.by === 'local' && batch.origin === LOCAL_EDIT_ORIGIN) return;
    const touched = emptyTouched();
    collectTouched(batch.events, touched);
    if (!hasPending(touched)) return;
    mergeTouched(pending, touched);
    drift.remote(touched.deltas);
    for (const text of touched.replaced) replacedInFlight?.add(text);
    // Undo and redo flush their own changes and report the result.
    if (capturing || !opened) return;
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

  /** The bytes of the parts the deck draws, as many as could be fetched. */
  async function initialAssets(): Promise<Record<string, Uint8Array>> {
    const wanted: [string, OpcAssetDescriptor][] = [];
    for (const part of doc.getMap(OPC_ASSETS).keys()) {
      const descriptor = assetDescriptor(doc, part);
      if (descriptor && assetHydration(part, descriptor) === 'open')
        wanted.push([part, descriptor]);
    }
    const fetched = await Promise.allSettled(
      wanted.map(async ([part, descriptor]) => {
        const bytes = await fetchAsset(descriptor);
        return { part, descriptor, bytes };
      })
    );
    const assets: Record<string, Uint8Array> = {};
    for (const outcome of fetched) {
      if (outcome.status === 'rejected') {
        report(outcome.reason);
        continue;
      }
      const { part, descriptor, bytes } = outcome.value;
      assets[part] = bytes;
      hydrated.set(part, descriptor.sha256);
    }
    return assets;
  }

  try {
    const assets = await initialAssets();
    // Read after the downloads: changes made meanwhile are in it (and are
    // given to the engine again below, which is harmless).
    await worker.open(
      key,
      readEntries(doc),
      peerSeed(),
      assets,
      options.parent
    );
  } catch (error) {
    // Nothing was opened: stop listening (a refused layout, say).
    closed = true;
    unsubscribe();
    undo.free();
    throw error;
  }
  opened = true;
  // Changes (and parts) that arrived while the assets downloaded.
  if (hasPending(pending)) flushSoon();

  /**
   * Hydrates on-demand binary parts (such as chart workbooks under
   * `/ppt/embeddings/*`) before duplicating slides or copying shapes/slides so
   * cloned part trees preserve their embedded targets.
   */
  async function hydrateDemandAssets(): Promise<void> {
    const needed: [string, OpcAssetDescriptor][] = [];
    for (const part of doc.getMap(OPC_ASSETS).keys()) {
      const descriptor = assetDescriptor(doc, part);
      if (
        descriptor &&
        assetHydration(part, descriptor) === 'demand' &&
        hydrated.get(part) !== descriptor.sha256
      ) {
        needed.push([part, descriptor]);
      }
    }
    if (needed.length === 0) return;
    const fetched = await Promise.allSettled(
      needed.map(async ([part, descriptor]) => ({
        part,
        descriptor,
        bytes: await fetchAsset(descriptor),
      }))
    );
    for (const outcome of fetched) {
      if (outcome.status === 'rejected') {
        report(outcome.reason);
        continue;
      }
      if (closed) return;
      const { part, descriptor, bytes } = outcome.value;
      if (assetDescriptor(doc, part)?.sha256 !== descriptor.sha256) continue;
      try {
        await worker.registerAsset(key, part, bytes);
        hydrated.set(part, descriptor.sha256);
      } catch (error) {
        report(error);
      }
    }
  }

  return {
    ...readers(key),
    copyShapes: (index, shapes) =>
      serial(async () => {
        await hydrateDemandAssets();
        return copyShapes(key, index, shapes);
      }),
    copySlides: (slides) =>
      serial(async () => {
        await hydrateDemandAssets();
        return copySlides(key, slides);
      }),
    // A chart's workbook and other parts the deck doesn't draw are fetched
    // when first asked for.
    embeddedBytes: async (part) => {
      const descriptor = assetDescriptor(doc, part);
      if (
        descriptor &&
        assetHydration(part, descriptor) === 'demand' &&
        hydrated.get(part) !== descriptor.sha256
      ) {
        const bytes = await fetchAsset(descriptor);
        await serial(async () => {
          if (closed) return;
          if (assetDescriptor(doc, part)?.sha256 !== descriptor.sha256) return;
          await worker.registerAsset(key, part, bytes);
          hydrated.set(part, descriptor.sha256);
        });
      }
      return worker.embeddedBytes(key, part);
    },
    asset: (part) => assetDescriptor(doc, part),
    assetUrl: options.assetUrl,
    apply: (ops, group) =>
      serial(async () => {
        // Remote changes queued before this edit reach the engine first,
        // and any arriving while those are applied: the edit is made against
        // the document as it is. From the last check on nothing runs in
        // between until changes arriving are caught as in flight.
        do {
          const earlier = await flushPending();
          if (earlier) notify(earlier);
        } while (!closed && hasPending(pending));
        if (ops.some((op) => op.op === 'duplicateSlide')) {
          await hydrateDemandAssets();
        }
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
        let outcome: Awaited<ReturnType<typeof applyEdits>> | undefined;
        let changes: CollabChange[];
        try {
          outcome = await worker.apply(key, ops, group);
          // New pictures and clips are uploaded before anything is written.
          changes = await offload(outcome.changes ?? []);
        } catch (error) {
          drift.abort();
          if (outcome?.changes?.length)
            await rollback(outcome.changes).catch(report);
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
        if (changes.length)
          writeEntryChanges(doc, changes, LOCAL_EDIT_ORIGIN, {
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
    onRemoteChange: (listener) => {
      remoteListeners.add(listener);
      return () => remoteListeners.delete(listener);
    },
    idle: () => serial(async () => {}),
    collaborative: true,
    close: () => {
      closed = true;
      unsubscribe();
      undo.free();
      remoteListeners.clear();
      worker.close(key);
    },
  };
}

/** Names of the shared maps, for hosts that inspect the document. */
export const PRESENTATION_CONTAINERS = PPTX_CONTAINERS;
