/**
 * Times the engine the way the editor drives it, through its worker: open,
 * outline, the first slide at stage size, the thumbnail strip, a text edit
 * with its re-renders, and save. `pptx-perf.browser.bench.ts` calls it on
 * corpus decks; `pptx_corpus bench` times the same steps natively.
 */

import { openWorkerPresentation } from '../queries/presentation-engine';

export interface BenchOptions {
  /** Stage width in pixels (the editor's slide at a 2× device pixel ratio). */
  stage: number;
  /** Thumbnail width in pixels (150 CSS pixels at 2×). */
  thumbnail: number;
  /** Runs per deck; the median is reported. */
  runs: number;
}

/** Milliseconds per step (medians over the runs). */
export interface BenchTiming {
  deck: string;
  slides: number;
  open: number;
  outline: number;
  firstSlide: number;
  thumbnails: number;
  edit: number;
  save: number;
  firstPaint: number;
}

const median = (values: number[]): number => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
};

async function pass(bytes: ArrayBuffer, options: BenchOptions) {
  let t = performance.now();
  const engine = await openWorkerPresentation(bytes.slice(0));
  const open = performance.now() - t;
  try {
    t = performance.now();
    const outline = await engine.outline();
    const outlineMs = performance.now() - t;
    const count = outline.slides.length;
    t = performance.now();
    if (count > 0) (await engine.render(0, options.stage)).close();
    const firstSlide = performance.now() - t;
    t = performance.now();
    for (let i = 0; i < count; i++) {
      (await engine.render(i, options.thumbnail)).close();
    }
    const thumbnails = performance.now() - t;
    const slide = outline.slides[0];
    const shape = slide?.shapes.find(
      (s) =>
        s.textEditable &&
        (s.kind === 'text' || s.kind === 'shape') &&
        (s.paragraphs?.[0]?.text ?? '') !== ''
    );
    t = performance.now();
    if (slide && shape) {
      await engine.apply(
        [
          {
            op: 'insertText',
            slide: slide.id,
            shape: shape.id,
            at: { paragraph: 0, offset: 0 },
            text: 'x',
          },
        ],
        'typing'
      );
      (await engine.render(0, options.stage)).close();
      (await engine.render(0, options.thumbnail)).close();
    }
    const edit = performance.now() - t;
    t = performance.now();
    await engine.save();
    const save = performance.now() - t;
    return {
      slides: count,
      steps: [open, outlineMs, firstSlide, thumbnails, edit, save],
    };
  } finally {
    engine.close();
  }
}

/** Times one deck fetched from `url`. */
export async function benchDeck(
  url: string,
  options: BenchOptions
): Promise<BenchTiming> {
  const bytes = await (await fetch(url)).arrayBuffer();
  const steps: number[][] = [[], [], [], [], [], []];
  let slides = 0;
  for (let run = 0; run < Math.max(1, options.runs); run++) {
    const result = await pass(bytes, options);
    slides = result.slides;
    result.steps.forEach((ms, i) => steps[i]?.push(ms));
  }
  const [open, outline, firstSlide, thumbnails, edit, save] = steps.map(median);
  return {
    deck: url,
    slides,
    open: open ?? 0,
    outline: outline ?? 0,
    firstSlide: firstSlide ?? 0,
    thumbnails: thumbnails ?? 0,
    edit: edit ?? 0,
    save: save ?? 0,
    firstPaint: (open ?? 0) + (outline ?? 0) + (firstSlide ?? 0),
  };
}
