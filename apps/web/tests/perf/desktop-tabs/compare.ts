// Compares two runs' results.json, phase by phase (medians), and prints a
// markdown table with the change. See README.md.
//
//   bun tests/perf/desktop-tabs/compare.ts <baseline results.json> <candidate results.json>
import { readFileSync } from 'node:fs';
import type { Results } from './types';

const [baselinePath, candidatePath] = process.argv.slice(2);
if (!baselinePath || !candidatePath) {
  console.log(
    'Usage: bun tests/perf/desktop-tabs/compare.ts <baseline results.json> <candidate results.json>'
  );
  process.exit(1);
}
const baseline = JSON.parse(readFileSync(baselinePath, 'utf8')) as Results;
const candidate = JSON.parse(readFileSync(candidatePath, 'utf8')) as Results;

const MB = 1024 * 1024;
const ROWS: { label: string; path: string; scale?: number; digits?: number }[] =
  [
    { label: 'CPU s, all processes', path: 'cpuSeconds.total', digits: 2 },
    { label: 'CPU s, renderer', path: 'cpuSeconds.renderer', digits: 2 },
    { label: 'CPU s, GPU', path: 'cpuSeconds.gpu', digits: 2 },
    { label: 'CPU s, browser', path: 'cpuSeconds.browser', digits: 2 },
    {
      label: 'PSS MB, total',
      path: 'memory.pssBytes.total',
      scale: MB,
      digits: 0,
    },
    {
      label: 'JS heap after GC MB',
      path: 'heap.retainedBytes',
      scale: MB,
      digits: 0,
    },
    { label: 'Script s', path: 'cdp.ScriptDuration', digits: 2 },
    { label: 'Layout s', path: 'cdp.LayoutDuration', digits: 2 },
    { label: 'Style recalc s', path: 'cdp.RecalcStyleDuration', digits: 2 },
    { label: 'Long tasks', path: 'longTasks.count', digits: 0 },
    { label: 'Long task ms', path: 'longTasks.totalMs', digits: 0 },
    { label: 'FPS', path: 'frames.fps', digits: 1 },
    { label: 'Dropped frames', path: 'frames.dropped', digits: 0 },
    { label: 'DOM nodes', path: 'domNodes', digits: 0 },
  ];

function change(before: number, after: number): string {
  if (!Number.isFinite(before) || !Number.isFinite(after) || before === 0)
    return '';
  const percent = ((after - before) / before) * 100;
  return `${percent > 0 ? '+' : ''}${percent.toFixed(0)}%`;
}

const sameConfig =
  JSON.stringify(baseline.config) === JSON.stringify(candidate.config);

const lines: string[] = [
  `# Desktop tabs: ${baseline.label} → ${candidate.label}`,
  '',
  `Load average at start: ${baseline.machine.loadAverageAtStart[0]} → ${candidate.machine.loadAverageAtStart[0]}`,
  '',
  ...(sameConfig
    ? []
    : [
        '**The runs used different settings (repeats, phase length, cycles or scenario); the numbers are not comparable.**',
        '',
      ]),
];
for (const phase of baseline.phases) {
  const other = candidate.phases.find((entry) => entry.name === phase.name);
  if (!other) continue;
  lines.push(
    `## ${phase.name}`,
    '',
    `| Metric | ${baseline.label} | ${candidate.label} | Change |`,
    '| --- | ---: | ---: | ---: |'
  );
  for (const row of ROWS) {
    const before = phase.median[row.path] / (row.scale ?? 1);
    const after = other.median[row.path] / (row.scale ?? 1);
    lines.push(
      `| ${row.label} | ${before.toFixed(row.digits)} | ${after.toFixed(row.digits)} | ${change(before, after)} |`
    );
  }
  lines.push('');
}

if (baseline.switchLatency && candidate.switchLatency) {
  const a = baseline.switchLatency;
  const b = candidate.switchLatency;
  lines.push(
    '## Tab switch latency (keydown to painted)',
    '',
    `| | ${baseline.label} | ${candidate.label} | Change |`,
    '| --- | ---: | ---: | ---: |'
  );
  lines.push(
    `| p50 ms | ${a.p50Ms.toFixed(0)} | ${b.p50Ms.toFixed(0)} | ${change(a.p50Ms, b.p50Ms)} |`
  );
  lines.push(
    `| p95 ms | ${a.p95Ms.toFixed(0)} | ${b.p95Ms.toFixed(0)} | ${change(a.p95Ms, b.p95Ms)} |`
  );
  lines.push('');
}

lines.push(
  '## Memory growth',
  '',
  `| Open tabs | heap MB ${baseline.label} | heap MB ${candidate.label} | PSS MB ${baseline.label} | PSS MB ${candidate.label} |`,
  '| ---: | ---: | ---: | ---: | ---: |'
);
for (const step of baseline.memoryGrowth) {
  const other = candidate.memoryGrowth.find(
    (entry) => entry.openTabs === step.openTabs
  );
  lines.push(
    `| ${step.openTabs} | ${(step.heapUsedBytes / MB).toFixed(0)} | ${other ? (other.heapUsedBytes / MB).toFixed(0) : ''} | ${(step.totalPssBytes / MB).toFixed(0)} | ${other ? (other.totalPssBytes / MB).toFixed(0) : ''} |`
  );
}
console.log(lines.join('\n'));
