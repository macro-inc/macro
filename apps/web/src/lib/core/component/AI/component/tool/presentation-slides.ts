import { t } from '@app/lib/i18n';

/** A stored render of one or more slides, as a presentation tool lists it. */
export interface SlideImageRef {
  fileId: string;
  slides: number[];
  width: number;
  height: number;
}

/** "Slide 2" or "Slides 1, 3, 4" for the slides a result's images show. */
export function shownSlides(images: readonly SlideImageRef[]): string {
  const slides = images.flatMap((image) => image.slides);
  if (slides.length === 0) return t('aiToolRows.noSlidesShown');
  return t('aiToolRows.shownSlides', {
    count: slides.length,
    slides: slides.join(', '),
  });
}
