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
  return slides.length === 1
    ? `Slide ${slides[0]}`
    : `Slides ${slides.join(', ')}`;
}
