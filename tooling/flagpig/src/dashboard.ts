// The dashboard page: `dashboard.html` with `palette.ts` (its logic,
// transpiled to JavaScript) inlined where the page says `/*PALETTE*/`, so it
// stays one self-contained page with no build step.

import { readFileSync } from 'node:fs';

export function dashboardPage(): string {
  const html = readFileSync(new URL('../dashboard.html', import.meta.url), 'utf8');
  const source = readFileSync(new URL('./palette.ts', import.meta.url), 'utf8');
  const logic = new Bun.Transpiler({ loader: 'ts' }).transformSync(source);
  if (!html.includes('/*PALETTE*/')) throw new Error('dashboard.html has no /*PALETTE*/ slot');
  return html.replace('/*PALETTE*/', () => logic);
}
