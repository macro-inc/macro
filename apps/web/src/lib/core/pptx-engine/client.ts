/**
 * The PPTX engine as the app calls it: async functions, worker behind them.
 *
 * One worker per tab, started on first use and kept, so the wasm module is
 * compiled once however many presentations are open. Each open presentation
 * is addressed by a caller-chosen `docKey`.
 */

import {
  timeWasmRequest,
  wasmEngineFailed,
  wasmEngineLoading,
} from '@app/lib/devtools/wasm';
import type { Span } from '@macro-inc/observability';
import type {
  HistoryState,
  PptxRequest,
  PptxResponse,
  WorkerTiming,
} from './protocol';
import {
  applyAttributes,
  endRequestSpan,
  type RenderTrace,
  type RequestTrace,
  renderAttributes,
  startRequestSpan,
} from './telemetry';
import type {
  CellRef,
  ClipboardPayload,
  CollabChange,
  CollabEntries,
  CollabFormat,
  DeckOutline,
  EditOp,
  EditResult,
  FindOptions,
  FontResolution,
  LinkRegion,
  PresetPath,
  ShapeGeometryInfo,
  SlideOutline,
  SmartArtCatalog,
  SmartArtPreviewPath,
  SmartArtPreviewSpec,
  TextLayoutInfo,
  TextMatch,
} from './types';

export type { HistoryState } from './protocol';
export type { RenderTrace } from './telemetry';

type Ok = Extract<PptxResponse, { ok: true }>;

interface Pending {
  resolve: (response: Ok) => void;
  reject: (error: Error, timing?: WorkerTiming) => void;
}

let worker: Worker | undefined;
const pending = new Map<number, Pending>();
let nextId = 0;

/**
 * Lazily constructed on purpose: on iOS, WKWebView deadlocks when a module
 * Worker is constructed eagerly over `tauri://` (apps/web/AGENTS.md).
 */
function ensureWorker(): Worker {
  if (worker) return worker;
  const started = new Worker(new URL('./pptx.worker.ts', import.meta.url), {
    type: 'module',
  });
  wasmEngineLoading('pptx_engine');
  started.addEventListener('message', (event: MessageEvent<PptxResponse>) => {
    const response = event.data;
    const waiting = pending.get(response.id);
    if (!waiting) return;
    pending.delete(response.id);
    if (response.ok) waiting.resolve(response);
    else waiting.reject(new Error(response.error), response.timing);
  });
  started.addEventListener('error', (event) => {
    // The worker died: nothing in flight will be answered, and every open
    // presentation died with it.
    const error = new Error(`pptx engine worker failed: ${event.message}`);
    wasmEngineFailed('pptx_engine', 'worker died');
    for (const waiting of pending.values()) waiting.reject(error);
    pending.clear();
    worker = undefined;
  });
  worker = started;
  return started;
}

type RequestBody = PptxRequest extends infer R
  ? R extends { id: number }
    ? Omit<R, 'id'>
    : never
  : never;

/**
 * Posts a request. With `trace`, the request is spanned from now until its
 * answer, with the worker's part as a child (see `./telemetry`).
 */
function request<K extends Ok['kind']>(
  body: RequestBody,
  expect: K,
  transfer: Transferable[] = [],
  trace?: RequestTrace
): Promise<Extract<Ok, { kind: K }>> {
  const id = nextId++;
  const span = trace && startRequestSpan(trace);
  const settle = (timing?: WorkerTiming, error?: unknown) => {
    if (span && trace) endRequestSpan(span, trace, timing, error);
  };
  const answer = new Promise<Extract<Ok, { kind: K }>>((resolve, reject) => {
    pending.set(id, {
      resolve: (response) => {
        if (response.kind === expect) {
          settle(response.timing);
          resolve(response as Extract<Ok, { kind: K }>);
        } else {
          const error = new Error(
            `unexpected ${response.kind} response to ${body.kind}`
          );
          settle(response.timing, error);
          reject(error);
        }
      },
      reject: (error, timing) => {
        settle(timing, error);
        reject(error);
      },
    });
    try {
      ensureWorker().postMessage({ ...body, id } as PptxRequest, transfer);
    } catch (error) {
      pending
        .get(id)
        ?.reject(error instanceof Error ? error : new Error(String(error)));
      pending.delete(id);
    }
  });
  return timeWasmRequest('pptx_engine', body.kind, answer);
}

/** Opens a presentation (the bytes are transferred to the worker). */
export async function openPresentation(
  docKey: string,
  bytes: ArrayBuffer,
  parent?: Span
): Promise<{ slideCount: number; size: [number, number] }> {
  const r = await request({ kind: 'open', docKey, bytes }, 'open', [bytes], {
    name: 'pptx.engine.open',
    sampling: 'perf',
    parent,
    attributes: {
      'pptx.doc_key': docKey,
      'pptx.open.source': 'bytes',
      'pptx.bytes': bytes.byteLength,
    },
  });
  return { slideCount: r.slideCount, size: r.size };
}

/**
 * Opens the presentation that shared Format 3 entries describe, with the
 * bytes of the `opcAssets` parts that were fetched (copied, not transferred:
 * callers keep them cached). `seed` (unique per peer) keeps the names and ids
 * of new parts from colliding.
 */
export async function openPresentationEntries(
  docKey: string,
  entries: CollabEntries,
  seed: number,
  assets: Record<string, Uint8Array>,
  parent?: Span
): Promise<{ slideCount: number; size: [number, number] }> {
  const json = JSON.stringify(entries);
  const r = await request(
    { kind: 'openEntries', docKey, entries: json, seed, assets },
    'open',
    [],
    {
      name: 'pptx.engine.open',
      sampling: 'perf',
      parent,
      attributes: {
        'pptx.doc_key': docKey,
        'pptx.open.source': 'entries',
        'pptx.bytes': json.length,
        'pptx.open.assets': Object.keys(assets).length,
      },
    }
  );
  return { slideCount: r.slideCount, size: r.size };
}

/**
 * Hydrates or replaces the bytes of an `opcAssets` part (copied); the engine
 * does not report it back as a local change.
 */
export async function registerPresentationAsset(
  docKey: string,
  part: string,
  bytes: Uint8Array
): Promise<void> {
  await request({ kind: 'registerAsset', docKey, part, bytes }, 'asset');
}

/** Drops the bytes of an `opcAssets` part, not reported as a local change. */
export async function removePresentationAsset(
  docKey: string,
  part: string
): Promise<void> {
  await request({ kind: 'removeAsset', docKey, part }, 'asset');
}

/**
 * Starts collaborative editing of an opened file in the layout `format`
 * names; resolves with every entry of the shared maps (the seed of a new
 * shared presentation).
 */
export async function enableCollab(
  docKey: string,
  seed: number,
  format: CollabFormat
): Promise<CollabChange[]> {
  return (
    await request(
      { kind: 'enableCollab', docKey, seed, format },
      'collab',
      [],
      {
        name: 'pptx.collab.enable',
        sampling: 'perf',
        attributes: { 'pptx.doc_key': docKey, 'pptx.collab.format': format },
      }
    )
  ).changes;
}

/** Applies shared-map changes made elsewhere (other peers, undo, redo). */
export async function applyCollabChanges(
  docKey: string,
  changes: CollabChange[]
): Promise<EditResult | null> {
  const r = await request(
    { kind: 'applyCollab', docKey, changes: JSON.stringify(changes) },
    'edit',
    [],
    {
      name: 'pptx.collab.apply',
      sampling: 'perf',
      attributes: {
        'pptx.doc_key': docKey,
        'pptx.collab.change_count': changes.length,
      },
    }
  );
  return r.result;
}

/** Releases a presentation's worker memory. */
export function closePresentation(docKey: string): void {
  void request({ kind: 'close', docKey }, 'close').catch((error: unknown) => {
    console.warn('[pptx-engine] presentation could not be closed', error);
  });
}

/** Slides, shapes, text, and layouts of the whole deck. */
export async function getOutline(docKey: string): Promise<DeckOutline> {
  return (
    await request({ kind: 'outline', docKey }, 'outline', [], {
      name: 'pptx.outline',
      sampling: 'perf',
      attributes: { 'pptx.doc_key': docKey },
    })
  ).outline;
}

/** One slide's outline. */
export async function getSlideOutline(
  docKey: string,
  index: number
): Promise<SlideOutline> {
  return (
    await request({ kind: 'slideOutline', docKey, index }, 'slideOutline')
  ).slide;
}

/** Renders a slide `width` pixels wide. */
export async function renderSlide(
  docKey: string,
  index: number,
  width: number,
  render?: RenderTrace
): Promise<ImageBitmap> {
  const rounded = Math.round(width);
  const r = await request(
    { kind: 'render', docKey, index, width: rounded },
    'render',
    [],
    {
      name: 'pptx.render',
      sampling: 'perf',
      attributes: {
        'pptx.doc_key': docKey,
        'pptx.render.kind': 'slide',
        ...renderAttributes(index, rounded, render),
      },
    }
  );
  return r.bitmap;
}

/**
 * Renders one layer of a slide: everything `without` a shape (the backdrop
 * while it is dragged or typed into) or `only` that shape.
 */
export async function renderSlideLayer(
  docKey: string,
  index: number,
  width: number,
  mode: 'without' | 'only',
  shape: number,
  render?: RenderTrace
): Promise<ImageBitmap> {
  const rounded = Math.round(width);
  const r = await request(
    { kind: 'renderLayer', docKey, index, width: rounded, mode, shape },
    'render',
    [],
    {
      name: 'pptx.render',
      sampling: 'perf',
      attributes: {
        'pptx.doc_key': docKey,
        'pptx.render.kind': `layer_${mode}`,
        'pptx.shape_id': shape,
        ...renderAttributes(index, rounded, render),
      },
    }
  );
  return r.bitmap;
}

/**
 * Renders the top-level shapes at z-order positions `start..end`, over the
 * background and inherited shapes when `backdrop` (slide show layers).
 */
export async function renderSlideSpan(
  docKey: string,
  index: number,
  width: number,
  start: number,
  end: number,
  backdrop: boolean,
  render?: RenderTrace
): Promise<ImageBitmap> {
  const rounded = Math.round(width);
  const r = await request(
    { kind: 'renderSpan', docKey, index, width: rounded, start, end, backdrop },
    'render',
    [],
    {
      name: 'pptx.render',
      sampling: 'perf',
      attributes: {
        'pptx.doc_key': docKey,
        'pptx.render.kind': 'span',
        'pptx.render.span_shapes': end - start,
        ...renderAttributes(index, rounded, render),
      },
    }
  );
  return r.bitmap;
}

/**
 * Caret stops and lines of a shape's text, or with `cell` of that table
 * cell's text (a merged cell's, for a cell it covers), placed where the
 * renderer draws it. `null` when the shape holds no text.
 */
export async function getTextLayout(
  docKey: string,
  index: number,
  shape: number,
  cell?: CellRef
): Promise<TextLayoutInfo | null> {
  return (
    await request(
      { kind: 'textLayout', docKey, index, shape, cell },
      'textLayout'
    )
  ).layout;
}

/** The bytes of a video or audio clip (`MediaOutline.part`). */
export async function getMediaBytes(
  docKey: string,
  part: string
): Promise<Uint8Array> {
  return (await request({ kind: 'mediaBytes', docKey, part }, 'mediaBytes'))
    .bytes;
}

/** The bytes of an embedded package, such as a chart's workbook
 * (`ChartDataSource.workbook`). */
export async function getEmbeddedBytes(
  docKey: string,
  part: string
): Promise<Uint8Array> {
  return (
    await request({ kind: 'embeddedBytes', docKey, part }, 'embeddedBytes')
  ).bytes;
}

/** A shape's outline as editable paths with its local → slide transform. */
export async function getGeometryPaths(
  docKey: string,
  index: number,
  shape: number
): Promise<ShapeGeometryInfo | null> {
  return (
    await request(
      { kind: 'geometryPaths', docKey, index, shape },
      'geometryPaths'
    )
  ).geometry;
}

/** The clickable areas of a slide: linked text first, then linked shapes. */
export async function getLinkRegions(
  docKey: string,
  index: number
): Promise<LinkRegion[]> {
  return (await request({ kind: 'linkRegions', docKey, index }, 'linkRegions'))
    .regions;
}

export interface EditOutcome {
  /** `null` when nothing was undone or redone. */
  result: EditResult | null;
  history: HistoryState;
  /** For a collaborative presentation, the shared-map changes owed. */
  changes?: CollabChange[];
}

/**
 * Applies a batch atomically. Batches sharing a `group` merge into one undo
 * step (a typing burst).
 */
export async function applyEdits(
  docKey: string,
  ops: EditOp[],
  group?: string
): Promise<EditOutcome> {
  const r = await request(
    { kind: 'apply', docKey, ops: JSON.stringify(ops), group },
    'edit',
    [],
    {
      name: 'pptx.apply',
      sampling: 'perf',
      attributes: { 'pptx.doc_key': docKey, ...applyAttributes(ops, group) },
    }
  );
  return { result: r.result, history: r.history, changes: r.changes };
}

/** Ends the current typing group. */
export async function breakEditGroup(docKey: string): Promise<EditOutcome> {
  const r = await request({ kind: 'breakGroup', docKey }, 'edit');
  return { result: r.result, history: r.history };
}

/** Undoes one step. */
export async function undoEdit(docKey: string): Promise<EditOutcome> {
  const r = await request({ kind: 'undo', docKey }, 'edit', [], {
    name: 'pptx.undo',
    sampling: 'perf',
    attributes: { 'pptx.doc_key': docKey },
  });
  return { result: r.result, history: r.history };
}

/** Redoes one step. */
export async function redoEdit(docKey: string): Promise<EditOutcome> {
  const r = await request({ kind: 'redo', docKey }, 'edit', [], {
    name: 'pptx.redo',
    sampling: 'perf',
    attributes: { 'pptx.doc_key': docKey },
  });
  return { result: r.result, history: r.history };
}

/** Serializes the current state to `.pptx` bytes. */
export async function savePresentation(docKey: string): Promise<Uint8Array> {
  const r = await request({ kind: 'save', docKey }, 'save', [], {
    name: 'pptx.engine.save',
    attributes: { 'pptx.doc_key': docKey },
  });
  return new Uint8Array(r.bytes);
}

/** Outlines of preset shapes at `width`×`height` points, for galleries. */
export async function getPresetPaths(
  names: string[],
  width: number,
  height: number
): Promise<Record<string, PresetPath[]>> {
  return (
    await request(
      { kind: 'presetPaths', docKey: '', names, width, height },
      'presetPaths'
    )
  ).paths;
}

/** SmartArt gallery previews (SVG paths), one per spec (`null` when unknown). */
export async function getSmartArtPreviews(
  specs: SmartArtPreviewSpec[]
): Promise<(SmartArtPreviewPath[] | null)[]> {
  return (
    await request(
      { kind: 'smartArtPreviews', docKey: '', specs },
      'smartArtPreviews'
    )
  ).previews;
}

/** The SmartArt layouts, color variations, and styles the galleries list. */
export async function getSmartArtCatalog(): Promise<SmartArtCatalog> {
  return (
    await request({ kind: 'smartArtCatalog', docKey: '' }, 'smartArtCatalog')
  ).catalog;
}

/**
 * A PNG of an equation written in the linear format, `size` points tall
 * text at `scale` pixels per point in `color` (`RRGGBB`), with empty slots
 * as dotted boxes. Rejects with what is wrong with the text.
 */
export async function renderEquation(
  latex: string,
  options: { display: boolean; size: number; scale: number; color: string }
): Promise<Uint8Array> {
  return (
    await request(
      { kind: 'renderEquation', docKey: '', latex, ...options },
      'png'
    )
  ).bytes;
}

/**
 * Copies shapes of slide `index` (back to front, with every part they use)
 * for a `pasteShapes` op, in this or another presentation.
 */
export async function copyShapes(
  docKey: string,
  index: number,
  shapes: number[]
): Promise<ClipboardPayload> {
  return (
    await request({ kind: 'copyShapes', docKey, index, shapes }, 'clipboard')
  ).payload;
}

/** Copies slides (by id) with their notes for a `pasteSlides` op. */
export async function copySlides(
  docKey: string,
  slides: number[]
): Promise<ClipboardPayload> {
  return (await request({ kind: 'copySlides', docKey, slides }, 'clipboard'))
    .payload;
}

/** Every occurrence of `query` in slide text, in slide order. */
export async function findText(
  docKey: string,
  query: string,
  options?: FindOptions
): Promise<TextMatch[]> {
  return (
    await request({ kind: 'findText', docKey, query, options }, 'matches')
  ).matches;
}

/**
 * Registers a font file (TTF, OTF, TTC, WOFF or WOFF2) for every open and
 * later presentation; resolves to the faces it added (0 when unreadable or
 * past the worker's budget). `key` names the file (its URL): one already
 * registered under it answers with its faces and is not added again. The
 * bytes are transferred to the worker.
 */
export async function registerFont(
  bytes: ArrayBuffer,
  key: string
): Promise<number> {
  return (
    await request(
      { kind: 'registerFont', docKey: '', bytes, key },
      'fontRegistered',
      [bytes]
    )
  ).faces;
}

/** The Latin font families a presentation's text names, most used first. */
export async function getFontFamilies(docKey: string): Promise<string[]> {
  return (await request({ kind: 'fontFamilies', docKey }, 'families')).families;
}

/**
 * The bytes of the font a presentation embeds and draws for `family` (its
 * regular face when it has one), or undefined when it embeds none.
 */
export async function getEmbeddedFontData(
  docKey: string,
  family: string
): Promise<Uint8Array | undefined> {
  return (
    (await request({ kind: 'embeddedFontData', docKey, family }, 'fontData'))
      .bytes ?? undefined
  );
}

/** Every character a presentation's text uses, each once. */
export async function getTextCharacters(docKey: string): Promise<string> {
  return (await request({ kind: 'textCharacters', docKey }, 'text')).text;
}

/** How each of `families` is drawn in a presentation (its embedded fonts included). */
export async function getFontResolution(
  docKey: string,
  families: string[]
): Promise<FontResolution[]> {
  return (
    await request(
      { kind: 'fontResolution', docKey, families },
      'fontResolution'
    )
  ).fonts;
}

/** The families the engine draws `family` with when it isn't registered, best first. */
export async function getFontSubstitutes(family: string): Promise<string[]> {
  return (
    await request({ kind: 'fontSubstitutes', docKey: '', family }, 'families')
  ).families;
}
