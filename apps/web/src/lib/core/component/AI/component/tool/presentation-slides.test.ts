import { describe, expect, it } from 'vitest';
import { shownSlides } from './presentation-slides';

describe('shownSlides', () => {
  it('names one slide', () => {
    expect(
      shownSlides([{ fileId: 'a', slides: [2], width: 1568, height: 882 }])
    ).toBe('Slide 2');
  });

  it('lists the slides of every image in order', () => {
    expect(
      shownSlides([
        { fileId: 'a', slides: [1, 3, 4, 6], width: 1568, height: 900 },
        { fileId: 'b', slides: [7], width: 1568, height: 470 },
      ])
    ).toBe('Slides 1, 3, 4, 6, 7');
  });

  it('says when no slide was shown', () => {
    expect(shownSlides([])).toBe('No slides shown');
  });
});
