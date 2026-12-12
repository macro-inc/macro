import {
  BADGE_COLUMN_WIDTH,
  GUTTER_MARGIN,
  THREAD_WIDTH,
} from '@block-pdf/signal/viewerThreeColumnLayout';
import { describe, expect, it } from 'vitest';
import {
  type CommentColumnLayout,
  layOutCommentColumn,
  type PdfCommentColumn,
} from './comment-column';

const LETTER = { width: 816, height: 1056 };
const LETTER_LANDSCAPE = { width: 1056, height: 816 };
const PAGE_BORDER = 15;
const VIEWER_HEIGHT = 860;

/** The viewer's width beside the app rail, with the Drive sidebar or a split. */
const PANES = [
  { name: '1600, sidebar closed', width: 1536 },
  { name: '1600, sidebar open', width: 1279 },
  { name: '1440, sidebar closed', width: 1376 },
  { name: '1440, sidebar open', width: 1119 },
  { name: '1280, sidebar closed', width: 1216 },
  { name: '1280, sidebar open', width: 959 },
  { name: '1600, split in two', width: 765 },
  { name: '1280, split in two', width: 605 },
];

function layOut(
  viewerWidth: number,
  options: { hasThreads: boolean; zoom?: number; widestPageWidth?: number }
) {
  return layOutCommentColumn({
    viewerWidth,
    viewerHeight: VIEWER_HEIGHT,
    pageWidth: LETTER.width,
    pageHeight: LETTER.height,
    widestPageWidth: options.widestPageWidth ?? LETTER.width,
    hasThreads: options.hasThreads,
    zoom: options.zoom ?? 'auto',
  });
}

/**
 * Where the comments end, as the page renders: pdf.js centers the bordered
 * page in the width the padding leaves; a card's right edge sits
 * THREAD_WIDTH - GUTTER_MARGIN past the page and a badge BADGE_COLUMN_WIDTH.
 */
function commentsRight(
  viewerWidth: number,
  layout: CommentColumnLayout,
  pageAt100 = LETTER.width
) {
  const pageWidth = layout.scale * pageAt100;
  const pageBox = pageWidth + 2 * PAGE_BORDER;
  const pageLeft = Math.max(0, (viewerWidth - layout.padding - pageBox) / 2);
  const pageRight = pageLeft + PAGE_BORDER + pageWidth;
  const reach: Record<PdfCommentColumn, number> = {
    cards: THREAD_WIDTH - GUTTER_MARGIN,
    badges: BADGE_COLUMN_WIDTH,
    none: 0,
  };
  return pageRight + reach[layout.column];
}

describe('comments beside a PDF page', () => {
  it.each(PANES)('end inside the viewer at $name', (pane) => {
    const layout = layOut(pane.width, { hasThreads: true });

    expect(commentsRight(pane.width, layout)).toBeLessThanOrEqual(pane.width);
  });

  it('show cards where they fit beside the page and badges elsewhere', () => {
    const columns = PANES.map(
      (pane) => layOut(pane.width, { hasThreads: true }).column
    );

    expect(columns).toEqual([
      'cards',
      'badges',
      'cards',
      'badges',
      'badges',
      'badges',
      'badges',
      'badges',
    ]);
  });

  it('keep the zoom of a page when comments appear on a desktop pane', () => {
    for (const width of [1536, 1279, 1376, 1119, 1216]) {
      const withComments = layOut(width, { hasThreads: true });
      const without = layOut(width, { hasThreads: false });

      expect(withComments.scale).toBe(without.scale);
    }
  });

  it('shrink a page that fills its pane by no more than the badges', () => {
    for (const width of [959, 765, 605]) {
      const withComments = layOut(width, { hasThreads: true });
      const without = layOut(width, { hasThreads: false });

      expect(withComments.scale * LETTER.width).toBeCloseTo(
        without.scale * LETTER.width - BADGE_COLUMN_WIDTH
      );
    }
  });

  it("follow the reader's zoom", () => {
    const zoomed = layOut(959, { hasThreads: true, zoom: 1 });
    const zoomedOut = layOut(959, { hasThreads: true, zoom: 0.6 });

    expect(zoomed).toMatchObject({ column: 'badges', scale: 1 });
    expect(commentsRight(959, zoomed)).toBeLessThanOrEqual(959);
    expect(zoomedOut).toMatchObject({ column: 'cards', scale: 0.6 });
    expect(commentsRight(959, zoomedOut)).toBeLessThanOrEqual(959);
  });

  it('clear the widest page of a document with a landscape page', () => {
    const mixed = { hasThreads: true, widestPageWidth: LETTER_LANDSCAPE.width };
    const layout = layOut(1536, mixed);
    const without = layOut(1536, { ...mixed, hasThreads: false });

    expect(layout).toMatchObject({ column: 'badges', scale: without.scale });
    expect(
      commentsRight(1536, layout, LETTER_LANDSCAPE.width)
    ).toBeLessThanOrEqual(1536);
  });

  it('leave the page where it is when a wide viewer has room beside it', () => {
    expect(layOut(1856, { hasThreads: true })).toMatchObject({
      column: 'cards',
      padding: 0,
    });
  });

  it('leave a document without comments at pdf.js zoom', () => {
    expect(layOut(1279, { hasThreads: false })).toEqual({
      column: 'none',
      scale: 1.25,
      padding: 0,
    });
    expect(layOut(959, { hasThreads: false }).scale * LETTER.width).toBe(
      959 - 40
    );
  });

  it('fit a landscape page to the viewer height as pdf.js does', () => {
    const layout = layOutCommentColumn({
      viewerWidth: 1536,
      viewerHeight: 500,
      pageWidth: LETTER_LANDSCAPE.width,
      pageHeight: LETTER_LANDSCAPE.height,
      widestPageWidth: LETTER_LANDSCAPE.width,
      hasThreads: true,
      zoom: 'auto',
    });

    expect(layout.scale).toBeCloseTo((500 - 5) / LETTER_LANDSCAPE.height);
  });
});
