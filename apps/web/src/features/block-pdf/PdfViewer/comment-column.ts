import {
  BADGE_COLUMN_WIDTH,
  CARD_COLUMN_WIDTH,
} from '@block-pdf/signal/viewerThreeColumnLayout';
import { match } from 'ts-pattern';
import { ZOOM_MIN } from './zoom';

// pdf.js's automatic zoom (ui_utils): the page fits the viewer's width less
// this padding, up to this scale, and a landscape page also fits its height.
const SCROLLBAR_PADDING = 40;
const VERTICAL_PADDING = 5;
const MAX_AUTO_SCALE = 1.25;

/**
 * What the viewer keeps free on the page's right for comments: room for the
 * cards, a narrow column of badges that open them, or nothing.
 */
export type PdfCommentColumn = 'cards' | 'badges' | 'none';

export type CommentColumnLayout = {
  column: PdfCommentColumn;
  scale: number;
  /** How far the page moves left to make room, as the viewer's right padding. */
  padding: number;
};

type PageInViewer = {
  viewerWidth: number;
  viewerHeight: number;
  /** The current page's size at 100%, which the automatic zoom fits. */
  pageWidth: number;
  pageHeight: number;
  /** The widest page's width at 100%: the column clears every page. */
  widestPageWidth: number;
};

export function pdfCommentColumnWidth(column: PdfCommentColumn): number {
  return match(column)
    .with('cards', () => CARD_COLUMN_WIDTH)
    .with('badges', () => BADGE_COLUMN_WIDTH)
    .with('none', () => 0)
    .exhaustive();
}

function autoScale(input: PageInViewer, columnWidth: number): number {
  const widthScale =
    (input.viewerWidth - SCROLLBAR_PADDING - columnWidth) / input.pageWidth;
  const heightScale =
    (input.viewerHeight - VERTICAL_PADDING) / input.pageHeight;
  const fitScale =
    input.pageWidth <= input.pageHeight
      ? widthScale
      : Math.min(widthScale, heightScale);
  return Math.max(ZOOM_MIN, Math.min(MAX_AUTO_SCALE, fitScale));
}

/**
 * Where comments go beside the pages. Cards go there only when they fit
 * beside every page at the zoom it has without them, so comments appearing
 * never rezoom it; otherwise badges, which take less room. `zoom` is the
 * reader's zoom, or 'auto' for pdf.js's automatic zoom, which fits the
 * current page beside the column it gets.
 */
export function layOutCommentColumn(
  input: PageInViewer & { hasThreads: boolean; zoom: number | 'auto' }
): CommentColumnLayout {
  const scaleWithoutColumn =
    input.zoom === 'auto' ? autoScale(input, 0) : input.zoom;
  const column = pickColumn({
    hasThreads: input.hasThreads,
    viewerWidth: input.viewerWidth,
    pageWidth: scaleWithoutColumn * input.widestPageWidth,
  });
  const columnWidth = pdfCommentColumnWidth(column);
  const scale =
    input.zoom === 'auto' ? autoScale(input, columnWidth) : input.zoom;
  // Each page is centered in the width the padding leaves, and a column ends
  // its width past its page, so this is the least padding that keeps the
  // widest page's column inside the viewer; more than the column itself never
  // helps.
  const padding =
    scale * input.widestPageWidth +
    2 * columnWidth +
    SCROLLBAR_PADDING -
    input.viewerWidth;
  return {
    column,
    scale,
    padding: Math.max(0, Math.min(columnWidth, padding)),
  };
}

function pickColumn(input: {
  hasThreads: boolean;
  viewerWidth: number;
  pageWidth: number;
}): PdfCommentColumn {
  if (!input.hasThreads) return 'none';
  const roomBesideCards =
    input.viewerWidth - SCROLLBAR_PADDING - CARD_COLUMN_WIDTH;
  return input.pageWidth <= roomBesideCards ? 'cards' : 'badges';
}
