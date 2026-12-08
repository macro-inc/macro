import { t } from '@app/lib/i18n';
import { describe, expect, it } from 'vitest';
import {
  canvasEditSummary,
  describedArtboardCount,
  describedLayerCount,
  describedPageCount,
  describedSlideCount,
  editPresentationSummary,
  illustratorSummary,
  photoshopSummary,
  readDesignSummary,
  readPresentationSummary,
} from './document-tool-summaries';

describe('document tool summaries', () => {
  it('reads counts from the first line of each description', () => {
    expect(
      describedSlideCount('Presentation: 12 slides, 960 × 540 pt (x grows…')
    ).toBe(12);
    expect(describedSlideCount('Presentation: 1 slide, 720 × 540 pt')).toBe(1);
    expect(describedSlideCount('something else')).toBeUndefined();
    expect(
      describedPageCount('Design: "Checkout (v2)" (3 pages)\n\nPage 1 "Cart"')
    ).toBe(3);
    expect(describedPageCount('Page 1 "Cart" (id 0:1)')).toBeUndefined();
    expect(
      describedLayerCount(
        'Photoshop document: 64 × 48 px, Rgb 8-bit, 72 ppi, 4 layers\nLayers (top to bottom):'
      )
    ).toBe(4);
    expect(describedLayerCount('Layers (top to bottom):')).toBeUndefined();
    expect(
      describedArtboardCount(
        'Illustrator document: 3 artboards, 2 layers\n- Artboard "Cover"'
      )
    ).toBe(3);
    expect(describedArtboardCount('- Artboard "Cover" (id 1)')).toBeUndefined();
  });

  it('gives the count when the description has one, else that it read it', () => {
    expect(readPresentationSummary('Presentation: 2 slides, 960 × 540')).toBe(
      t('aiToolRows.slides', { count: 2 })
    );
    expect(readPresentationSummary('something else')).toBe(
      t('aiToolRows.read')
    );
    expect(readDesignSummary('Design: untitled (1 page)')).toBe(
      t('aiToolRows.pages', { count: 1 })
    );
    expect(readDesignSummary('Page 1')).toBe(t('aiToolRows.read'));
    expect(
      photoshopSummary(
        'Photoshop document: 10 × 10 px, Rgb 8-bit, 72 ppi, 1 layer'
      )
    ).toBe(t('aiToolRows.layers', { count: 1 }));
    expect(photoshopSummary('Layers')).toBe(t('aiToolRows.read'));
    expect(
      illustratorSummary('Illustrator document: 3 artboards, 2 layers')
    ).toBe(t('aiToolRows.artboards', { count: 3 }));
    expect(illustratorSummary('- Artboard')).toBe(t('aiToolRows.read'));
    expect(canvasEditSummary(4)).toBe(t('aiToolRows.operations', { count: 4 }));
  });

  it('calls a copy with no edits copied, and counts the changes otherwise', () => {
    expect(editPresentationSummary(true, 0)).toBe(t('aiToolRows.copied'));
    expect(editPresentationSummary(true, 2)).toBe(
      t('aiToolRows.changesSaved', { count: 2 })
    );
    expect(editPresentationSummary(false, 0)).toBe(
      t('aiToolRows.changesSaved', { count: 0 })
    );
  });
});
