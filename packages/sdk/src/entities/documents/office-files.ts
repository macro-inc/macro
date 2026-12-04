import type {
  CreatedItem,
  EditOp,
  WordDocumentOperation,
} from '../../../generated/storage/types.gen';
import type { MacroClient } from '../../utils/client';
import { StaticImage } from '../images/image';
import type { Document } from './document';

/**
 * One PowerPoint edit operation, discriminated by `op` (`setText`,
 * `formatText`, `addShape`, `addSlide`, `setChartData`, `replaceText`, ...).
 * Slides and shapes are addressed by the ids `readPresentation()` reports,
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

/** What a presentation edit did. */
export interface PresentationEditResult {
  /** Slides and shapes the operations created, in order. */
  created: PresentationCreatedItem[];
  /**
   * Whether slides were added, removed or reordered, or the slide size or
   * sections changed.
   */
  structureChanged: boolean;
  /** The changed slides as they now read. */
  changedSlides: string;
}

/** An edited copy of a presentation, created as a new document. */
export interface PresentationCopy extends PresentationEditResult {
  /** The new presentation. */
  document: Document;
}

/**
 * A PNG of one or more slides from `Document.renderPresentation`, kept as the
 * caller's static file. Several slides share one image as a two-column grid,
 * left to right, then top to bottom.
 */
export class PresentationRenderImage extends StaticImage {
  /** @internal Built from the render response. */
  constructor(
    client: MacroClient,
    id: string,
    /** Image width in pixels. */
    override readonly width: number,
    /** Image height in pixels. */
    override readonly height: number,
    /** 1-based slide numbers the image shows, in grid order. */
    readonly slides: number[],
  ) {
    super(id, `${client.hosts['static-files']}/file/${id}`, width, height);
  }

  /** Serialize the render without its client. */
  override toJSON() {
    return { ...super.toJSON(), slides: this.slides };
  }
}

/** Slides rendered by `Document.renderPresentation`. */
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
