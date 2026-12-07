// Where the renderer's CPU goes in phase A (quiet doc active), under
// controls: with or without the five background tabs, with or without the
// background load, and without the probe's animation-frame loop. Each
// variant runs on a fresh page: per-thread CPU over the phase, then a trace
// of every process. `--diagnose <variants>` in run.ts; see README.md.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { originalPositionFor, TraceMap } from '@jridgewell/trace-mapping';
import { chromium } from '@playwright/test';
import { Stack } from './api';
import {
  type BenchConfig,
  log,
  type Measured,
  mountAll,
  openApp,
  wait,
} from './bench';
import { cpuDelta } from './processes';
import { BackgroundLoad, type Seeded, seed } from './scenario';
import { sampleThreads, type ThreadUse, threadDelta } from './threads';
import {
  captureTrace,
  type Symbolicate,
  saveTrace,
  summarizeTrace,
  type ThreadTrace,
} from './trace';

type Variant = {
  description: string;
  allTabs: boolean;
  load: boolean;
  frameProbe: boolean;
};

export const VARIANTS: Record<string, Variant> = {
  full: {
    description: 'Six tabs (five parked), background load, probe rAF loop on',
    allTabs: true,
    load: true,
    frameProbe: true,
  },
  'quiet-only': {
    description: 'Only the quiet doc tab, background load on',
    allTabs: false,
    load: true,
    frameProbe: true,
  },
  'no-load': {
    description: 'Six tabs, background load stopped',
    allTabs: true,
    load: false,
    frameProbe: true,
  },
  'quiet-no-load': {
    description: 'Only the quiet doc tab, no background load',
    allTabs: false,
    load: false,
    frameProbe: true,
  },
  'no-frame-probe': {
    description: 'Six tabs, background load, probe rAF loop off',
    allTabs: true,
    load: true,
    frameProbe: false,
  },
};

const SETTLE_MS = 15_000;

/**
 * Original function names and files for profiled frames, from the staged
 * bundle's source maps (`<file>.js.map` beside each chunk).
 */
function sourceMaps(frontendDir: string): Symbolicate {
  const maps = new Map<string, TraceMap | undefined>();
  return (url, line, column) => {
    const file = url.split('?')[0].split('/').at(-1);
    if (!file?.endsWith('.js')) return undefined;
    if (!maps.has(file)) {
      const path = join(frontendDir, `${file}.map`);
      maps.set(
        file,
        existsSync(path) ? new TraceMap(readFileSync(path, 'utf8')) : undefined
      );
    }
    const map = maps.get(file);
    if (!map) return undefined;
    const position = originalPositionFor(map, { line: line + 1, column });
    if (!position.source) return undefined;
    const source = position.source.replace(/^.*?(src\/|node_modules\/)/, '$1');
    return `${position.name ?? '(anonymous)'} ${source}:${position.line}`;
  };
}

type VariantResult = {
  name: string;
  description: string;
  measureSeconds: number;
  cpuSeconds: Record<string, number>;
  /** CDP Performance.getMetrics deltas over the measured window, seconds. */
  cdp: Record<string, number>;
  threads: ThreadUse[];
  /** The same threads while the trace ran: the profiler's own overhead shows here. */
  threadsWhileTracing: ThreadUse[];
  traceSeconds: number;
  trace: ThreadTrace[];
  load: Record<string, number>;
};

async function measureVariant(
  measured: Measured,
  name: string,
  variant: Variant,
  measureSeconds: number,
  traceSeconds: number,
  browser: Parameters<typeof captureTrace>[0],
  load: BackgroundLoad,
  outDir: string,
  symbolicate: Symbolicate
): Promise<VariantResult> {
  await wait(SETTLE_MS);
  const loadBefore = { ...load.counts };
  const before = measured.processes();
  const threadsBefore = sampleThreads();
  const cdpBefore = await measured.cdpMetrics();
  await wait(measureSeconds * 1000);
  const cdpAfter = await measured.cdpMetrics();
  const threadsAfter = sampleThreads();
  const after = measured.processes();
  const cpu = cpuDelta(before, after);

  log(`${name}: tracing ${traceSeconds}s`);
  const tracingBefore = sampleThreads();
  const events = await captureTrace(browser, traceSeconds);
  const tracingAfter = sampleThreads();
  if (name === 'full') saveTrace(join(outDir, `trace-${name}.json`), events);

  return {
    name,
    description: variant.description,
    measureSeconds,
    cpuSeconds: {
      total: Object.values(cpu).reduce((sum, value) => sum + value, 0),
      ...cpu,
    },
    cdp: Object.fromEntries(
      [
        'ScriptDuration',
        'TaskDuration',
        'LayoutDuration',
        'RecalcStyleDuration',
      ].map((metric) => [
        metric,
        (cdpAfter[metric] ?? 0) - (cdpBefore[metric] ?? 0),
      ])
    ),
    threads: threadDelta(threadsBefore, threadsAfter).filter(
      (thread) => thread.cpuSeconds >= 0.05
    ),
    threadsWhileTracing: threadDelta(tracingBefore, tracingAfter).filter(
      (thread) => thread.cpuSeconds >= 0.05
    ),
    traceSeconds,
    trace: summarizeTrace(events, symbolicate).slice(0, 12),
    load: Object.fromEntries(
      Object.entries(load.counts).map(([key, value]) => [
        key,
        value - loadBefore[key as keyof typeof loadBefore],
      ])
    ),
  };
}

function markdown(config: BenchConfig, results: VariantResult[]): string {
  const lines = [
    `# Phase A CPU diagnosis: ${config.label}`,
    '',
    `App ${config.app.dir} @ ${config.app.commit}.`,
    '',
    '| Variant | CPU s (all) | renderer | GPU | browser | utility | Script s | Task s |',
    '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |',
  ];
  for (const result of results) {
    const cpu = result.cpuSeconds;
    lines.push(
      `| ${result.name}: ${result.description} | ${cpu.total.toFixed(1)} | ${cpu.renderer.toFixed(1)} | ${cpu.gpu.toFixed(1)} | ${cpu.browser.toFixed(1)} | ${cpu.utility.toFixed(1)} | ${result.cdp.ScriptDuration.toFixed(2)} | ${result.cdp.TaskDuration.toFixed(1)} |`
    );
  }
  for (const result of results) {
    lines.push(
      '',
      `## ${result.name}`,
      '',
      `Load: ${JSON.stringify(result.load)}`,
      ''
    );
    lines.push(
      '| Process | Thread | Threads | CPU s |',
      '| --- | --- | ---: | ---: |'
    );
    for (const thread of result.threads.slice(0, 20)) {
      lines.push(
        `| ${thread.kind} ${thread.pid} | ${thread.name} | ${thread.threads} | ${thread.cpuSeconds.toFixed(2)} |`
      );
    }
    lines.push(
      '',
      `While tracing (${result.traceSeconds} s; the profiler adds its own cost): ` +
        result.threadsWhileTracing
          .slice(0, 8)
          .map(
            (thread) =>
              `${thread.kind} ${thread.name} ${thread.cpuSeconds.toFixed(2)} s`
          )
          .join(', ')
    );
    for (const thread of result.trace.slice(0, 6)) {
      lines.push(
        '',
        `### Trace: ${thread.process} ${thread.pid} / ${thread.thread} (${thread.tid}), task CPU ${thread.taskCpuSeconds.toFixed(2)} s, profiled ${(thread.profiledMs / 1000).toFixed(2)} s`,
        '',
        'Self time by event: ' +
          thread.events
            .slice(0, 12)
            .map((event) => `${event.name} ${event.selfMs.toFixed(0)} ms`)
            .join(', ')
      );
      if (thread.functions.length > 0) {
        lines.push(
          '',
          'Self time by function: ' +
            thread.functions
              .slice(0, 15)
              .map((fn) => `${fn.name} ${fn.selfMs.toFixed(0)} ms`)
              .join(', ')
        );
      }
      if (thread.functionCalls.length > 0) {
        lines.push(
          '',
          `Top-level microtasks ${thread.topLevelMicrotasksMs.toFixed(0)} ms. FunctionCall by callee: ` +
            thread.functionCalls
              .slice(0, 12)
              .map(
                (call) =>
                  `${call.name} ${call.totalMs.toFixed(0)} ms (${call.count})`
              )
              .join(', ')
        );
      }
      if (thread.appFunctions.length > 0) {
        lines.push(
          '',
          'Time with app code on the stack: ' +
            thread.appFunctions
              .slice(0, 20)
              .map((fn) => `${fn.name} ${fn.totalMs.toFixed(0)} ms`)
              .join(', ')
        );
      }
    }
  }
  return `${lines.join('\n')}\n`;
}

export async function runDiagnosis(
  config: BenchConfig,
  names: string[],
  measureSeconds: number,
  traceSeconds: number
) {
  const stack = new Stack(config.origin, config.modelEmulatorUrl);
  log('seeding');
  const seeded: Seeded = await seed(stack, log);
  writeFileSync(
    join(config.outDir, 'seeded.json'),
    JSON.stringify(seeded, null, 2)
  );
  const load = new BackgroundLoad(stack, seeded);
  const browser = await chromium.launch({
    executablePath: config.chromium,
    headless: true,
    args: [
      '--enable-precise-memory-info',
      '--no-first-run',
      '--no-default-browser-check',
    ],
  });

  const symbolicate = sourceMaps(config.frontendDir);
  const results: VariantResult[] = [];
  let loadRunning = false;
  try {
    for (const name of names) {
      const variant = VARIANTS[name];
      if (!variant) throw new Error(`unknown variant ${name}`);
      log(`${name}: ${variant.description}`);
      if (variant.load && !loadRunning) {
        load.start();
        loadRunning = true;
      }
      if (!variant.load && loadRunning) {
        await load.stop();
        loadRunning = false;
      }
      const tabs = variant.allTabs ? seeded.tabs : seeded.tabs.slice(0, 1);
      const { context, measured } = await openApp(
        browser,
        config,
        seeded,
        tabs,
        {
          frameProbe: variant.frameProbe,
        }
      );
      if (variant.allTabs) await mountAll(measured, tabs, config.outDir);
      results.push(
        await measureVariant(
          measured,
          name,
          variant,
          measureSeconds,
          traceSeconds,
          browser,
          load,
          config.outDir,
          symbolicate
        )
      );
      await context.close();
      writeFileSync(
        join(config.outDir, 'diagnosis.json'),
        JSON.stringify(results, null, 2)
      );
      writeFileSync(
        join(config.outDir, 'diagnosis.md'),
        markdown(config, results)
      );
    }
  } finally {
    await load.stop();
    await browser.close();
  }
}
