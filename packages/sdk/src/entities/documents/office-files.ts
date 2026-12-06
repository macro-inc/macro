import type {
  CreatedItem,
  EditOp,
  WordDocumentOperation,
} from '../../../generated/storage/types.gen';
import type { StaticImage } from '../images/image';

/**
 * One PowerPoint edit operation, discriminated by `op` (`setText`,
 * `formatText`, `addShape`, `addSlide`, `setChartData`, `replaceText`, ...).
 * Slides and shapes are addressed by the ids `Presentation.read()` returns,
 * positions and sizes are in points, and colors are RRGGBB hex or theme names.
 */
export type PresentationEditOperation = EditOp;

/**
 * One Word edit operation, discriminated by `type` (`replaceText`, `setText`,
 * `formatText`, `insertParagraph`, `delete`, `setStyle`, `addComment`).
 * Paragraphs and blocks are addressed by the ids `readWord()` reports.
 */
export type WordEditOperation = WordDocumentOperation;

/** A slide, shape or section a presentation edit created. */
export type PresentationCreatedItem = CreatedItem;

/** A PNG of slides from `Presentation.render`, a static file. */
export interface PresentationRenderImage {
  /** The PNG; pass it in a code-mode result's `images` to look at it. */
  image: StaticImage;
  /** 1-based slides it shows, in two columns when there are several. */
  slides: number[];
}

/** Slides rendered by `Presentation.render`. */
export interface PresentationRender {
  /** Slides in the deck. */
  slideCount: number;
  /**
   * At most two images: one per slide for one or two slides, otherwise
   * sheets of up to four slides.
   */
  images: PresentationRenderImage[];
  /** Slides asked for but not rendered: a call renders at most 8. */
  omitted: number[];
}

/** Options for `Document.editWord`. */
export interface WordEditOptions {
  /**
   * Record the edits as tracked changes (`true`) or apply them directly
   * (`false`). Omit to follow the document's own Track Changes setting.
   */
  trackChanges?: boolean;
  /**
   * Name the tracked changes and comments are attributed to. Omit to use the
   * requesting user's name; pass one only when the user names someone else.
   */
  author?: string;
}
