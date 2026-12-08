/**
 * Playwright global setup: refuses to run the suite against a pptx-engine
 * wasm built from other sources than the checkout's. A stale wasm makes
 * tests fail (or pass) for reasons the code under test doesn't have.
 * `just ensure-pptx-engine-wasm` rebuilds it when the inputs changed.
 */

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const stamp = fileURLToPath(
  new URL(
    '../../../src/lib/core/pptx-engine/wasm/input-key.txt',
    import.meta.url
  )
);

export default function checkWasm() {
  const want = execFileSync('just', ['pptx-engine-wasm-key'], {
    cwd: webDirectory,
    encoding: 'utf8',
  }).trim();
  let have = '';
  try {
    have = readFileSync(stamp, 'utf8').trim();
  } catch {
    // No stamp: built by hand, or not built.
  }
  if (have !== want) {
    throw new Error(
      `The pptx-engine wasm was built from other sources (key ${have || 'missing'}, ` +
        `the checkout's is ${want}). Run \`just ensure-pptx-engine-wasm\` in apps/web.`
    );
  }
}
