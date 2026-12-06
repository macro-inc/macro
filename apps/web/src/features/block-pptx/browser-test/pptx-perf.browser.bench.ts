/**
 * Engine timings in the browser (wasm in its worker), per corpus deck, over
 * the same steps as `pptx_corpus bench`. Run from apps/web:
 *
 *   bunx playwright test -c src/features/block-pptx/browser-test/bench.config.ts
 *
 * PPTX_BENCH_ONLY (comma-separated substrings) narrows the decks,
 * PPTX_BENCH_RUNS sets the runs per deck, and PPTX_BENCH_OUT writes JSON.
 */

import { readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { test } from '@playwright/test';

const CORPUS = fileURLToPath(
  new URL(
    '../../../../../../crates/engines/pptx/pptx_engine/tests/corpus/',
    import.meta.url
  )
);

function decks(): string[] {
  const only = (process.env.PPTX_BENCH_ONLY ?? '')
    .split(',')
    .filter((s) => s !== '');
  return ['generated', 'wild']
    .flatMap((dir) =>
      readdirSync(`${CORPUS}${dir}`)
        .filter((f) => f.endsWith('.pptx'))
        .map((f) => `${dir}/${f}`)
    )
    .filter((d) => only.length === 0 || only.some((o) => d.includes(o)))
    .sort();
}

function runs(): number {
  const raw = process.env.PPTX_BENCH_RUNS ?? '3';
  const n = Number(raw);
  if (!Number.isInteger(n) || n < 1)
    throw new Error(`PPTX_BENCH_RUNS must be a positive integer, not "${raw}"`);
  return n;
}

test('pptx engine timings', async ({ page }) => {
  const options = { stage: 1920, thumbnail: 300, runs: runs() };
  // No deck open, so no editor renders on the bench's worker.
  await page.goto('/?bench');
  await page.waitForFunction(() => typeof window.pptxBench === 'function');
  // Warm the worker, the wasm module and the fonts once, untimed.
  await page.evaluate(([deck, o]) => window.pptxBench(deck, o), [
    'generated/kitchen-sink-financial.pptx',
    { ...options, runs: 1 },
  ] as const);
  const results = [];
  for (const deck of decks()) {
    const timing = await page.evaluate(([d, o]) => window.pptxBench(d, o), [
      deck,
      options,
    ] as const);
    results.push({ ...timing, deck });
    console.log(
      [
        deck.padEnd(58),
        timing.slides,
        timing.open.toFixed(1),
        timing.outline.toFixed(1),
        timing.firstSlide.toFixed(1),
        timing.thumbnails.toFixed(1),
        timing.edit?.toFixed(1) ?? '-',
        timing.save.toFixed(1),
        timing.firstPaint.toFixed(1),
      ].join('\t')
    );
  }
  const out = process.env.PPTX_BENCH_OUT;
  if (out)
    writeFileSync(out, JSON.stringify({ ...options, decks: results }, null, 2));
});
