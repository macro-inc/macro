/**
 * The capabilities the PPTX editor needs from its host: one open
 * presentation engine, a way to persist new versions, and permissions.
 * Production wiring lives in `pptx-block.tsx`; the browser fixture supplies
 * its own.
 */

import type { PersistenceStorage } from '@app/lib/persistence';
import type { GoogleFontSource } from '@core/fonts/google-source';
import type { RenderTrace } from '@core/pptx-engine/telemetry';
import type {
  CellRef,
  ClipboardPayload,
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
} from '@core/pptx-engine/types';
import { type Accessor, createContext, type JSX, useContext } from 'solid-js';

/** The fonts a presentation engine draws with, and adding to them. */
export interface PresentationFonts {
  /** The Latin font families the deck's text names, most used first. */
  families: () => Promise<string[]>;
  /** The bytes of the font the deck embeds and draws for `family`, if any. */
  embeddedData: (family: string) => Promise<Uint8Array | undefined>;
  /** Every character the deck's text uses, each once. */
  characters: () => Promise<string>;
  /** How each family is drawn (the deck's embedded fonts included). */
  resolve: (families: string[]) => Promise<FontResolution[]>;
  /** The families the engine draws `family` with when it isn't registered. */
  substitutes: (family: string) => Promise<string[]>;
  /**
   * Adds a font file (transferred) for every deck, named by `key` (its URL;
   * a file registered before is not added twice); resolves to its faces.
   */
  register: (bytes: ArrayBuffer, key: string) => Promise<number>;
}

/** A stored version of the deck. */
export interface StoredPresentation {
  bytes: ArrayBuffer;
  /** Its document version id. */
  version: number;
}

/** What became of a save. */
export type PresentationSaveOutcome =
  /** Stored as this new version. */
  | { saved: number }
  /** Refused: this version was stored after the expected one. */
  | { conflict: number };

/** Undo/redo availability after a change. */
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

export interface EditOutcome {
  /** `null` when an undo/redo had nothing to do. */
  result: EditResult | null;
  history: HistoryState;
}

/** One open presentation. Every call is answered in the order it was made. */
export interface PresentationEngine {
  outline: () => Promise<DeckOutline>;
  slideOutline: (index: number) => Promise<SlideOutline>;
  /**
   * Renders slide `index` `width` pixels wide. `trace` says who asked, for
   * the render's span.
   */
  render: (
    index: number,
    width: number,
    trace?: RenderTrace
  ) => Promise<ImageBitmap>;
  /** Everything except `shape` (`without`), or the shape alone (`only`). */
  renderLayer: (
    index: number,
    width: number,
    mode: 'without' | 'only',
    shape: number,
    trace?: RenderTrace
  ) => Promise<ImageBitmap>;
  /**
   * The top-level shapes at z-order positions `start..end`, over the
   * background and inherited shapes when `backdrop` (slide show layers).
   */
  renderSpan?: (
    index: number,
    width: number,
    start: number,
    end: number,
    backdrop: boolean,
    trace?: RenderTrace
  ) => Promise<ImageBitmap>;
  /** The bytes of a video or audio clip (`MediaOutline.part`). */
  mediaBytes?: (part: string) => Promise<Uint8Array>;
  /** The bytes of an embedded package, such as a chart's workbook. */
  embeddedBytes?: (part: string) => Promise<Uint8Array>;
  /** A slide's clickable link areas (slide shows follow them). */
  linkRegions?: (index: number) => Promise<LinkRegion[]>;
  /**
   * A shape's outline as editable paths in shape-local points, with its
   * local → slide transform (Edit Points); `null` for groups and frames.
   */
  geometryPaths?: (
    index: number,
    shape: number
  ) => Promise<ShapeGeometryInfo | null>;
  /**
   * A shape's text laid out for carets, or with `cell` a table cell's (a
   * merged cell's, for a cell it covers); `null` when it holds no text.
   */
  textLayout: (
    index: number,
    shape: number,
    cell?: CellRef
  ) => Promise<TextLayoutInfo | null>;
  /** Applies a batch atomically; batches sharing `group` merge into one undo step. */
  apply: (ops: EditOp[], group?: string) => Promise<EditOutcome>;
  breakGroup: () => Promise<EditOutcome>;
  undo: () => Promise<EditOutcome>;
  redo: () => Promise<EditOutcome>;
  /** The current presentation as `.pptx` bytes. */
  save: () => Promise<Uint8Array>;
  /** Copies shapes of slide `index` for a `pasteShapes` op (any presentation). */
  copyShapes: (index: number, shapes: number[]) => Promise<ClipboardPayload>;
  /** Copies slides (by id) with their notes for a `pasteSlides` op. */
  copySlides: (slides: number[]) => Promise<ClipboardPayload>;
  /** Every occurrence of `query` in slide text, in slide order. */
  findText: (query: string, options?: FindOptions) => Promise<TextMatch[]>;
  /**
   * Replaces the open presentation with a newer stored version (its bytes
   * are transferred), dropping its undo history. Rejects, keeping the
   * current one, when they can't be read. A collaborative engine instead
   * brings that version's changes into the shared presentation, keeping
   * everyone's other edits.
   */
  reopen: (latest: StoredPresentation) => Promise<void>;
  /** Releases the engine's memory. */
  close: () => void;
  /** Outlines of preset shapes at `width`×`height` points, for galleries. */
  presetPaths?: (
    names: string[],
    width: number,
    height: number
  ) => Promise<Record<string, PresetPath[]>>;
  /**
   * A PNG of an equation in the linear format (`size` points, `scale`
   * pixels per point, `color` `RRGGBB`), for the equation editor; rejects
   * with what is wrong with the text.
   */
  renderEquation?: (
    latex: string,
    options: { display: boolean; size: number; scale: number; color: string }
  ) => Promise<Uint8Array>;
  /** SmartArt gallery previews, one per spec (`null` for unknown layouts). */
  smartArtPreviews?: (
    specs: SmartArtPreviewSpec[]
  ) => Promise<(SmartArtPreviewPath[] | null)[]>;
  /** The SmartArt layouts, color variations, and styles the galleries list. */
  smartArtCatalog?: () => Promise<SmartArtCatalog>;
  /** The engine's fonts; absent where the engine has none to add to. */
  fonts?: PresentationFonts;
  /** Whether other people edit the same presentation live. */
  collaborative?: boolean;
  /**
   * Collaborative engines: calls `listener` after changes made elsewhere
   * (other people) reached the engine; returns an unsubscribe.
   */
  onRemoteChange?: (
    listener: (result: EditResult, history: HistoryState) => void
  ) => () => void;
  /**
   * Collaborative engines: the highest stored version the shared
   * presentation holds, when known.
   */
  storedVersion?: () => number | undefined;
  /** Told about each version this editor stored. */
  onSaved?: (version: number) => void;
}

/** Where a collaborator is: a slide and the shapes they selected. */
export type PresentationSelection = {
  slide: number;
  shapes: number[];
  /** Whether they are typing in the shape. */
  editing: boolean;
};

export interface PresentationPeer {
  peerId: string;
  userId?: string;
  name: string;
  color: string;
  selection: PresentationSelection;
}

/** Live presence of the other people in a collaborative presentation. */
export interface PresentationCollaboration {
  peers: Accessor<PresentationPeer[]>;
  /** Shares where this person is (`undefined` when nowhere). */
  setSelection: (selection: PresentationSelection | undefined) => void;
  status: Accessor<'connected' | 'connecting' | 'offline'>;
}

export interface PptxEditorContext {
  engine: PresentationEngine;
  /**
   * Stores bytes as the document's new version if `expectedVersion` is still
   * the latest; otherwise stores nothing and names the latest. Rejects when
   * the save fails.
   */
  persist: (
    bytes: Uint8Array,
    expectedVersion: number
  ) => Promise<PresentationSaveOutcome>;
  /** The stored version the editor opened. */
  storedVersion: number;
  /** Whether the viewer may edit. */
  canEdit: Accessor<boolean>;
  /** File name for downloads (with extension). */
  fileName: Accessor<string>;
  /** Hands a file to the user (download); a .pptx unless `mimeType` says otherwise. */
  download: (bytes: Uint8Array, fileName: string, mimeType?: string) => void;
  /** Reports a failure to the user. */
  notifyError: (message: string) => void;
  /** Tells the user about something that is not a failure. */
  notifyInfo?: (message: string) => void;
  /** Warns the user about something that may cost them work. */
  notifyWarning?: (message: string) => void;
  /**
   * Calls `onChange` when the stored file changes outside this editor (an
   * AI edit, say); returns an unsubscribe. Hosts without such signals omit it.
   */
  watchStoredFile?: (onChange: () => void) => () => void;
  /** Downloads the latest stored version, to bring in outside changes. */
  fetchLatest?: () => Promise<StoredPresentation>;
  /** Quiet period before an automatic save (ms); `0` saves only on demand. */
  autosaveDelay?: number;
  /** Presence of other people, for collaborative presentations. */
  collaboration?: PresentationCollaboration;
  /**
   * The person using the editor, as comments they write name them. Hosts
   * that don't know omit it; the editor then signs comments "Author".
   */
  currentUser?: Accessor<CommentAuthor>;
  /**
   * Where fonts the deck names, or someone picks, are downloaded from
   * (Google Fonts); without it the picker offers the engine's fonts only.
   */
  googleFonts?: GoogleFontSource;
  /**
   * Remembers whether the ribbon shows its tabs only (PowerPoint's
   * Ctrl+F1). Hosts without a place to keep it omit it; the choice then
   * lasts as long as the editor.
   */
  ribbonTabsOnly?: PersistenceStorage<boolean>;
}

/** Who writes a comment: a display name and optional initials. */
export interface CommentAuthor {
  name: string;
  initials?: string;
}

const Context = createContext<PptxEditorContext>();

export function PptxEditorProvider(props: {
  context: PptxEditorContext;
  children: JSX.Element;
}) {
  return (
    <Context.Provider value={props.context}>{props.children}</Context.Provider>
  );
}

export function usePptxEditorContext(): PptxEditorContext {
  const context = useContext(Context);
  if (!context) throw new Error('PptxEditorProvider is required');
  return context;
}
