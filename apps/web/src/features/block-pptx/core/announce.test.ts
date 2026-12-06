import type { ShapeOutline } from '@core/pptx-engine/types';
import { describe, expect, it } from 'vitest';
import { selectionAnnouncement, slideName } from './announce';

const shape = (over: Partial<ShapeOutline>) =>
  ({ id: 2, name: 'Title 1', kind: 'text', ...over }) as ShapeOutline;

describe('announcements', () => {
  it('names the slide, then the selection', () => {
    const slide = slideName(1, 8, 'Agenda');
    expect(slide).toBe('Slide 2 of 8: Agenda');
    expect(slideName(0, 3)).toBe('Slide 1 of 3');
    expect(selectionAnnouncement([], slide)).toBe(slide);
    expect(selectionAnnouncement([shape({})], slide)).toBe(
      'Title 1, text box, selected'
    );
    expect(
      selectionAnnouncement(
        [shape({ name: 'Logo', kind: 'picture', altText: 'Company logo' })],
        slide
      )
    ).toBe('Logo, picture, Company logo, selected');
    expect(selectionAnnouncement([shape({}), shape({ id: 3 })], slide)).toBe(
      '2 objects selected'
    );
  });
});
