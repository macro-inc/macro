/**
 * Times the engine the way the editor drives it, through its worker: open,
 * outline, the first slide at stage size, the thumbnail strip, a text edit
 * with its re-renders, and save. `pptx-perf.browser.bench.ts` calls it on
 * corpus decks; `pptx_corpus bench` times the same steps natively.
 */

import { openWorkerPresentation } from '../../../src/features/block-pptx/queries/presentation-engine';

export interface BenchOptions {
  /** Stage width in pixels (the editor's slide at a 2× device pixel ratio). */
  stage: number;
  /** Thumbnail width in pixels (150 CSS pixels at 2×). */
  thumbnail: number;
  /** Runs per deck (a positive integer); the median is reported. */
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
  /** `null` when the first slide has no text to edit. */
  edit: number | null;
  save: number;
  /** Open, outline and first slide, summed per run. */
  firstPaint: number;
}

const median = (values: number[]): number => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
};

/** One timed pass's milliseconds; `edit` is undefined without text to edit. */
interface Pass {
  slides: number;
  open: number;
  outline: number;
  firstSlide: number;
  thumbnails: number;
  edit: number | undefined;
  save: number;
  firstPaint: number;
}

async function pass(bytes: ArrayBuffer, options: BenchOptions): Promise<Pass> {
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
    let edit: number | undefined;
    if (slide && shape) {
      t = performance.now();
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
      edit = performance.now() - t;
    }
    t = performance.now();
    await engine.save();
    const save = performance.now() - t;
    return {
      slides: count,
      open,
      outline: outlineMs,
      firstSlide,
      thumbnails,
      edit,
      save,
      firstPaint: open + outlineMs + firstSlide,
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
  if (!Number.isInteger(options.runs) || options.runs < 1)
    throw new Error(`runs must be a positive integer, not ${options.runs}`);
  const bytes = await (await fetch(url)).arrayBuffer();
  const passes: Pass[] = [];
  for (let run = 0; run < options.runs; run++) {
    passes.push(await pass(bytes, options));
  }
  const medianOf = (step: (p: Pass) => number | undefined) =>
    median(passes.flatMap((p) => step(p) ?? []));
  const edits = passes.flatMap((p) => p.edit ?? []);
  return {
    deck: url,
    slides: passes[0]?.slides ?? 0,
    open: medianOf((p) => p.open),
    outline: medianOf((p) => p.outline),
    firstSlide: medianOf((p) => p.firstSlide),
    thumbnails: medianOf((p) => p.thumbnails),
    edit: edits.length > 0 ? median(edits) : null,
    save: medianOf((p) => p.save),
    firstPaint: medianOf((p) => p.firstPaint),
  };
}
