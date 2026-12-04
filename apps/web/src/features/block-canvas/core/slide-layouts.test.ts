import { describe, expect, it } from 'vitest';
import { isSlideSource, parseSlide } from './slide-document';
import { SLIDE_LAYOUTS, slideLayoutHtml } from './slide-layouts';

describe('slide layouts', () => {
  it.each(SLIDE_LAYOUTS)(
    '%s is one slide under the id it is given',
    (layout) => {
      const html = slideLayoutHtml(layout, 'slide-1');
      // A layout that is not a slide would drop out of the deck as it is added.
      expect(isSlideSource(html)).toBe(true);
      expect(parseSlide(html)?.section.id).toBe('slide-1');
      expect(parseSlide(html)?.template.content.children).toHaveLength(1);
    }
  );
});
