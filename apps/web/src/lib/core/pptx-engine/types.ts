/**
 * The JSON shapes exchanged with `pptx_engine` (crates/engines/pptx). The
 * engine's wire types are generated into `./generated/types.ts` from the Rust
 * types (`just gen-pptx-engine-types` in apps/web); never restate one here.
 * This file adds only TypeScript-side names: narrower unions over values the
 * engine takes as plain strings, and names for parts of `EditOp`.
 */

import type {
  DeltaOp,
  EditOp,
  Entries,
  GlowOptions,
  ReflectionOptions,
  ReflectionPreset,
  ShadowOptions,
  ShadowPreset,
  ShapeKindName,
  SoftEdgeOptions,
} from './generated/types';

export type * from './generated/types';

export type ShapeKind = ShapeKindName;
export type CollabEntries = Entries;
export type TextDeltaOp = DeltaOp;

/** `setHeaderFooter`'s fields. */
export type HeaderFooterPatch = Omit<
  Extract<EditOp, { op: 'setHeaderFooter' }>,
  'op' | 'dateFormat'
> & { dateFormat?: DateFormat };

/** `setTransition`'s fields. */
export type TransitionPatch = Omit<
  Extract<EditOp, { op: 'setTransition' }>,
  'op' | 'kind'
> & { kind: TransitionKind };

/** The comment operations. */
export type CommentOp = Extract<
  EditOp,
  {
    op:
      | 'addComment'
      | 'replyComment'
      | 'editComment'
      | 'resolveComment'
      | 'deleteComment'
      | 'deleteAllComments';
  }
>;

export type EditableChartKind =
  | 'bar'
  | 'column'
  | 'line'
  | 'pie'
  | 'doughnut'
  | 'area';

export type DateFormat =
  | 'datetime1'
  | 'datetime2'
  | 'datetime3'
  | 'datetime4'
  | 'datetime5'
  | 'datetime6'
  | 'datetime7'
  | 'datetime8'
  | 'datetime9'
  | 'datetime10'
  | 'datetime11'
  | 'datetime12'
  | 'datetime13';

export type TransitionKind =
  | 'none'
  | 'cut'
  | 'fade'
  | 'push'
  | 'wipe'
  | 'split'
  | 'reveal'
  | 'randomBar'
  | 'shape'
  | 'uncover'
  | 'cover'
  | 'zoom'
  | 'dissolve'
  | 'flash'
  | 'morph';

export type EntranceEffect =
  | 'appear'
  | 'fade'
  | 'flyIn'
  | 'floatIn'
  | 'split'
  | 'wipe'
  | 'shape'
  | 'wheel'
  | 'randomBars'
  | 'growTurn'
  | 'zoom'
  | 'swivel'
  | 'bounce';

export type EmphasisEffect =
  | 'pulse'
  | 'colorPulse'
  | 'teeter'
  | 'spin'
  | 'growShrink'
  | 'desaturate'
  | 'darken'
  | 'lighten'
  | 'transparency'
  | 'boldFlash'
  | 'wave';

export type ExitEffect =
  | 'disappear'
  | 'fadeOut'
  | 'flyOut'
  | 'floatOut'
  | 'split'
  | 'wipe'
  | 'shape'
  | 'wheel'
  | 'randomBars'
  | 'shrinkTurn'
  | 'zoom'
  | 'swivel'
  | 'bounce';

export type ShadowSpec = 'none' | ShadowPreset | ShadowOptions;

export type GlowSpec = 'none' | GlowOptions;

export type SoftEdgeSpec = 'none' | SoftEdgeOptions;

export type ReflectionSpec = 'none' | ReflectionPreset | ReflectionOptions;

export type ClipboardPayload = string;

export const MASTER_ID_BASE = 2147483648;

export type ChartTypeKind =
  | EditableChartKind
  | 'scatter'
  | 'bubble'
  | 'radar'
  | 'stock'
  | 'surface';

export type CombinedChartKind = 'bar' | 'column' | 'line' | 'area';

export type ChartStyle =
  | 'marker'
  | 'lineMarker'
  | 'line'
  | 'smoothMarker'
  | 'smooth'
  | 'standard'
  | 'filled'
  | '3d'
  | 'wireframe3d'
  | 'contour'
  | 'wireframeContour';

export type CollabFormat = 1 | 2 | 3;

/**
 * An `opcAssets` value: the JSON descriptor of a binary part's bytes in
 * private document-scoped storage (`office_assets_core::AssetDescriptor`).
 * It is stored in the Loro document, not exchanged with the engine.
 */
export type OpcAssetDescriptor = {
  /** `doc:<sha256>`. */
  blob_ref: string;
  sha256: string;
  content_type: string;
  byte_len: number;
};
