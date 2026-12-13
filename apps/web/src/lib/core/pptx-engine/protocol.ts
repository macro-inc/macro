/**
 * The messages exchanged with the PPTX engine worker.
 *
 * Requests and responses are correlated by `id`. The worker holds every open
 * document by `docKey` and serves requests strictly in order, so an edit is
 * always applied before a render posted after it.
 */

import type {
  CellRef,
  ClipboardPayload,
  CollabChange,
  CollabFormat,
  DeckOutline,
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

interface Base {
  id: number;
  docKey: string;
}

export type PptxRequest =
  | (Base & { kind: 'open'; bytes: ArrayBuffer })
  /**
   * Opens shared collaborative entries (Format 3 `CollabEntries` JSON) with
   * the bytes of the `opcAssets` parts that were fetched.
   */
  | (Base & {
      kind: 'openEntries';
      entries: string;
      seed: number;
      assets: Record<string, Uint8Array>;
    })
  /**
   * Starts collaborative editing of an opened file in the layout `format`
   * names; answers every entry.
   */
  | (Base & { kind: 'enableCollab'; seed: number; format: CollabFormat })
  /** Applies shared-map changes (`CollabChange[]` JSON) made elsewhere. */
  | (Base & { kind: 'applyCollab'; changes: string })
  /** Hydrates or replaces an `opcAssets` part's bytes; answers `asset`. */
  | (Base & { kind: 'registerAsset'; part: string; bytes: Uint8Array })
  /** Drops an `opcAssets` part's bytes; answers `asset`. */
  | (Base & { kind: 'removeAsset'; part: string })
  | (Base & { kind: 'close' })
  | (Base & { kind: 'outline' })
  | (Base & { kind: 'slideOutline'; index: number })
  | (Base & { kind: 'render'; index: number; width: number })
  | (Base & {
      kind: 'renderLayer';
      index: number;
      width: number;
      mode: 'without' | 'only';
      shape: number;
    })
  /** Top-level shapes at z-order positions `start..end` (slide show layers). */
  | (Base & {
      kind: 'renderSpan';
      index: number;
      width: number;
      start: number;
      end: number;
      backdrop: boolean;
    })
  /** A shape's text, or with `cell` the text of that table cell. */
  | (Base & {
      kind: 'textLayout';
      index: number;
      shape: number;
      cell?: CellRef;
    })
  /** The bytes of a video or audio clip. */
  | (Base & { kind: 'mediaBytes'; part: string })
  | (Base & { kind: 'embeddedBytes'; part: string })
  /** The clickable areas of a slide. */
  | (Base & { kind: 'linkRegions'; index: number })
  /** A shape's outline as editable paths (Edit Points). */
  | (Base & { kind: 'geometryPaths'; index: number; shape: number })
  | (Base & { kind: 'apply'; ops: string; group?: string })
  | (Base & { kind: 'breakGroup' })
  | (Base & { kind: 'undo' })
  | (Base & { kind: 'redo' })
  | (Base & { kind: 'save' })
  /** Preset shape outlines for galleries (no document needed). */
  | (Base & {
      kind: 'presetPaths';
      names: string[];
      width: number;
      height: number;
    })
  /** SmartArt gallery previews (no document needed). */
  | (Base & { kind: 'smartArtPreviews'; specs: SmartArtPreviewSpec[] })
  /** The SmartArt layouts, colors, and styles (no document needed). */
  | (Base & { kind: 'smartArtCatalog' })
  /** Copies shapes of slide `index` (by id); answers `clipboard`. */
  | (Base & { kind: 'copyShapes'; index: number; shapes: number[] })
  /** Copies slides (by id) with their notes; answers `clipboard`. */
  | (Base & { kind: 'copySlides'; slides: number[] })
  /** Finds text on every slide; answers `matches`. */
  | (Base & { kind: 'findText'; query: string; options?: FindOptions })
  /**
   * Registers a font file for every presentation (no document needed);
   * answers `fontRegistered` with the faces it added. `key` names the file
   * (its URL): a file already registered under it is not added again.
   */
  | (Base & { kind: 'registerFont'; bytes: ArrayBuffer; key: string })
  /** The Latin font families the text names; answers `families`. */
  | (Base & { kind: 'fontFamilies' })
  /** The bytes of the embedded font drawn for `family`; answers `fontData`. */
  | (Base & { kind: 'embeddedFontData'; family: string })
  /** Every character the text uses, each once; answers `text`. */
  | (Base & { kind: 'textCharacters' })
  /** How each family is drawn; answers `fontResolution`. */
  | (Base & { kind: 'fontResolution'; families: string[] })
  /** The families the engine substitutes for one (no document needed). */
  | (Base & { kind: 'fontSubstitutes'; family: string })
  /** Renders linear text as a PNG (no document needed); answers `png`. */
  | (Base & {
      kind: 'renderEquation';
      latex: string;
      display: boolean;
      size: number;
      scale: number;
      color: string;
    });

/** History availability, reported after every state change. */
export interface HistoryState {
  canUndo: boolean;
  canRedo: boolean;
  /**
   * The step undo would revert, named the same on the redo side once
   * undone, so the editor can keep notes about it (where the caret was).
   */
  undoStep?: number;
  /** The step redo would re-apply. */
  redoStep?: number;
}

/**
 * When the worker received, started, and finished a request, as Unix time in
 * milliseconds. The worker exports no spans; the page records these under
 * the request's span.
 */
export interface WorkerTiming {
  receivedAt: number;
  startedAt: number;
  finishedAt: number;
}

export type PptxResponse = PptxAnswer & { timing?: WorkerTiming };

type PptxAnswer =
  | {
      id: number;
      ok: true;
      kind: 'open';
      slideCount: number;
      size: [number, number];
    }
  | { id: number; ok: true; kind: 'close' }
  | { id: number; ok: true; kind: 'asset' }
  | { id: number; ok: true; kind: 'outline'; outline: DeckOutline }
  | { id: number; ok: true; kind: 'slideOutline'; slide: SlideOutline }
  | {
      id: number;
      ok: true;
      kind: 'render';
      bitmap: ImageBitmap;
      millis: number;
    }
  | { id: number; ok: true; kind: 'textLayout'; layout: TextLayoutInfo | null }
  | { id: number; ok: true; kind: 'linkRegions'; regions: LinkRegion[] }
  | {
      id: number;
      ok: true;
      kind: 'geometryPaths';
      geometry: ShapeGeometryInfo | null;
    }
  | { id: number; ok: true; kind: 'mediaBytes'; bytes: Uint8Array }
  | { id: number; ok: true; kind: 'embeddedBytes'; bytes: Uint8Array }
  | {
      id: number;
      ok: true;
      kind: 'edit';
      result: EditResult | null;
      history: HistoryState;
      /** For a collaborative presentation, the shared-map changes owed. */
      changes?: CollabChange[];
    }
  | { id: number; ok: true; kind: 'collab'; changes: CollabChange[] }
  | { id: number; ok: true; kind: 'save'; bytes: ArrayBuffer }
  | {
      id: number;
      ok: true;
      kind: 'presetPaths';
      paths: Record<string, PresetPath[]>;
    }
  | {
      id: number;
      ok: true;
      kind: 'smartArtPreviews';
      previews: (SmartArtPreviewPath[] | null)[];
    }
  | { id: number; ok: true; kind: 'smartArtCatalog'; catalog: SmartArtCatalog }
  | { id: number; ok: true; kind: 'clipboard'; payload: ClipboardPayload }
  | { id: number; ok: true; kind: 'matches'; matches: TextMatch[] }
  | { id: number; ok: true; kind: 'png'; bytes: Uint8Array }
  | { id: number; ok: true; kind: 'fontRegistered'; faces: number }
  | { id: number; ok: true; kind: 'families'; families: string[] }
  | { id: number; ok: true; kind: 'fontData'; bytes: Uint8Array | null }
  | { id: number; ok: true; kind: 'text'; text: string }
  | { id: number; ok: true; kind: 'fontResolution'; fonts: FontResolution[] }
  | { id: number; ok: false; error: string };
