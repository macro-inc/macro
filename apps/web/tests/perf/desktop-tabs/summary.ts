// Medians over repeats, and the markdown summary written next to the JSON.
import type { PhaseSample, Results } from './types';

export function median(values: number[]): number {
  const sorted = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (sorted.length === 0) return Number.NaN;
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 0
    ? (sorted[middle - 1] + sorted[middle]) / 2
    : sorted[middle];
}

export function percentile(values: number[], fraction: number): number {
  const sorted = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (sorted.length === 0) return Number.NaN;
  const index = Math.min(
    sorted.length - 1,
    Math.ceil(fraction * sorted.length) - 1
  );
  return sorted[Math.max(0, index)];
}

/** The median of every numeric leaf across repeats, keyed by dotted path. */
export function medianOf(samples: PhaseSample[]): Record<string, number> {
  const byPath = new Map<string, number[]>();
  const walk = (value: unknown, path: string) => {
    if (typeof value === 'number') {
      const list = byPath.get(path) ?? [];
      list.push(value);
      byPath.set(path, list);
      return;
    }
    if (value && typeof value === 'object' && !Array.isArray(value)) {
      for (const [key, child] of Object.entries(value)) {
        walk(child, path ? `${path}.${key}` : key);
      }
    }
  };
  for (const sample of samples) walk(sample.metrics, '');
  return Object.fromEntries(
    [...byPath].map(([path, values]) => [path, median(values)])
  );
}

const MB = 1024 * 1024;

function fixed(value: number | undefined, digits = 1): string {
  return value === undefined || !Number.isFinite(value)
    ? 'n/a'
    : value.toFixed(digits);
}

export function markdownSummary(results: Results): string {
  const lines: string[] = [];
  lines.push(`# Desktop tabs benchmark: ${results.label}`);
  lines.push('');
  lines.push(`- Run: ${results.startedAt} → ${results.finishedAt}`);
  lines.push(`- App: ${results.app.dir} @ ${results.app.commit}`);
  lines.push(
    `- Chromium ${results.browser.version}, ${results.config.repeats} repeats per phase (median shown), ${results.config.phaseSeconds}s phases`
  );
  lines.push(
    `- Machine load average (1/5/15 min) at start: ${results.machine.loadAverageAtStart.join(' / ')}; ${results.machine.cpus} CPUs`
  );
  lines.push('');
  lines.push(
    '| Phase | CPU s (all) | renderer | GPU | browser | CPU % of 1 core | PSS MB | heap after GC MB | script s | layout s | style s | long tasks (n / ms) | FPS | dropped frames | DOM nodes |'
  );
  lines.push(
    '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |'
  );
  for (const phase of results.phases) {
    const m = phase.median;
    lines.push(
      `| ${phase.name} | ${fixed(m['cpuSeconds.total'], 2)} | ${fixed(m['cpuSeconds.renderer'], 2)} | ${fixed(m['cpuSeconds.gpu'], 2)} | ${fixed(m['cpuSeconds.browser'], 2)} | ${fixed(m.cpuPercentOfOneCore)} | ${fixed(m['memory.pssBytes.total'] / MB, 0)} | ${fixed(m['heap.retainedBytes'] / MB, 0)} | ${fixed(m['cdp.ScriptDuration'], 2)} | ${fixed(m['cdp.LayoutDuration'], 2)} | ${fixed(m['cdp.RecalcStyleDuration'], 2)} | ${fixed(m['longTasks.count'], 0)} / ${fixed(m['longTasks.totalMs'], 0)} | ${fixed(m['frames.fps'])} | ${fixed(m['frames.dropped'], 0)} | ${fixed(m.domNodes, 0)} |`
    );
  }
  lines.push('');

  const latency = results.switchLatency;
  if (latency) {
    lines.push(
      `Tab switch, keydown to target painted (${latency.samples.length} switches): p50 ${fixed(latency.p50Ms, 0)} ms, p95 ${fixed(latency.p95Ms, 0)} ms, max ${fixed(latency.maxMs, 0)} ms.`
    );
    lines.push('');
  }

  if (results.memoryGrowth.length > 0) {
    lines.push(
      '| Open tabs | heap used MB | renderer PSS MB | total PSS MB | DOM nodes |'
    );
    lines.push('| ---: | ---: | ---: | ---: | ---: |');
    for (const step of results.memoryGrowth) {
      lines.push(
        `| ${step.openTabs} | ${fixed(step.heapUsedBytes / MB, 0)} | ${fixed(step.rendererPssBytes / MB, 0)} | ${fixed(step.totalPssBytes / MB, 0)} | ${step.domNodes} |`
      );
    }
    lines.push('');
  }

  lines.push(
    'CPU seconds are per phase (utime+stime from /proc, summed per Chromium process type); compare those across runs, not wall-clock, on a loaded machine.'
  );
  return `${lines.join('\n')}\n`;
}
