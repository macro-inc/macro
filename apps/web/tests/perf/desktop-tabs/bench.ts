// The measurement itself, run inside the isolated network namespace and the
// memory-capped systemd scope `run.ts` starts: launch Chromium, open the six
// tabs, and run the phases while the background load runs.
import { readFileSync, writeFileSync } from 'node:fs';
import { cpus } from 'node:os';
import { join } from 'node:path';
import {
  type Browser,
  type CDPSession,
  chromium,
  type Page,
} from '@playwright/test';
import { Stack } from './api';
import {
  cpuDelta,
  loadAverage,
  type ProcessSample,
  sampleProcesses,
  totalsByKind,
} from './processes';
import {
  BackgroundLoad,
  SCENARIO,
  type Seeded,
  seed,
  type TabEntity,
} from './scenario';
import { markdownSummary, medianOf, percentile } from './summary';
import type {
  MemoryGrowthStep,
  PhaseMetrics,
  PhaseResult,
  PhaseSample,
  Results,
} from './types';

export type BenchConfig = {
  label: string;
  origin: string;
  modelEmulatorUrl: string;
  chromium: string;
  memoryMax: string;
  repeats: number;
  phaseSeconds: number;
  switchCycles: number;
  outDir: string;
  app: Results['app'];
  stack: Results['stack'];
  /** A run's seeded.json to reuse instead of seeding (harness debugging only). */
  reuseSeed?: string;
  /** Run the phase A CPU diagnosis (diagnose.ts) instead of the benchmark. */
  diagnose?: { variants: string[]; traceSeconds: number };
  /** The stack's staged frontend (with source maps). */
  frontendDir: string;
};

export const SETTLE_MS = 5_000;
const SWITCH_TIMEOUT_MS = 30_000;
/** Pause after each switch is painted, before the next keydown. */
const SWITCH_GAP_MS = 300;
const VIEWPORT = { width: 1512, height: 945 };

export const log = (line: string) => console.log(`[desktop-tabs] ${line}`);
export const wait = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms));

type Probe = {
  longTasks: { count: number; totalMs: number };
  frames: { count: number; dropped: number; longestGapMs: number };
  domNodes: number;
};

/** What probe.js puts on the page's window. */
declare global {
  interface Window {
    __desktopTabsBench: {
      reset(): void;
      snapshot(): Probe;
      markerVisible(marker: string): boolean;
      armSwitch(marker: string, timeoutMs: number): void;
      pendingSwitch: Promise<{ keydownToPaintMs: number }>;
    };
  }
}

export class Measured {
  constructor(
    readonly page: Page,
    readonly cdp: CDPSession,
    private readonly outDir: string
  ) {}

  /** Every Chromium process: the run's pid namespace holds only this one. */
  processes(): ProcessSample[] {
    return sampleProcesses();
  }

  /** The scope's cgroup, read from the browser process's own entry. */
  cgroupBytes(samples: ProcessSample[]): number {
    const browser = samples.find((sample) => sample.kind === 'browser');
    if (!browser) return Number.NaN;
    const path = readFileSync(`/proc/${browser.pid}/cgroup`, 'utf8')
      .trim()
      .split(':')
      .at(-1);
    try {
      return Number(
        readFileSync(`/sys/fs/cgroup${path}/memory.current`, 'utf8')
      );
    } catch {
      return Number.NaN;
    }
  }

  async cdpMetrics(): Promise<Record<string, number>> {
    const { metrics } = await this.cdp.send('Performance.getMetrics');
    return Object.fromEntries(
      metrics.map((metric) => [metric.name, metric.value])
    );
  }

  async collectGarbage() {
    await this.cdp.send('HeapProfiler.collectGarbage');
  }

  async resetProbe() {
    await this.page.evaluate(() => window.__desktopTabsBench.reset());
  }

  async probe(): Promise<Probe> {
    return this.page.evaluate(() => window.__desktopTabsBench.snapshot());
  }

  /** Presses Ctrl+`number` (Cmd on macOS) and resolves when `tab` is painted. */
  async switchTo(number: number, tab: TabEntity): Promise<number> {
    await this.page.evaluate(
      ({ marker, timeout }) =>
        window.__desktopTabsBench.armSwitch(marker, timeout),
      { marker: tab.marker, timeout: SWITCH_TIMEOUT_MS }
    );
    await this.page.keyboard.press(`ControlOrMeta+${number}`);
    try {
      const result = await this.page.evaluate(
        () => window.__desktopTabsBench.pendingSwitch
      );
      return result.keydownToPaintMs;
    } catch (error) {
      const shot = join(this.outDir, `switch-to-${number}-failed.png`);
      await this.page.screenshot({ path: shot });
      throw new Error(
        `switch to tab ${number} (${tab.name}) failed; see ${shot}`,
        { cause: error }
      );
    }
  }

  async waitVisible(tab: TabEntity) {
    await this.page.waitForFunction(
      (marker) => window.__desktopTabsBench.markerVisible(marker),
      tab.marker,
      { timeout: 120_000, polling: 250 }
    );
  }
}

/**
 * Waits for the app to leave sign-in. A new local account lands in
 * onboarding (on the login URL); local builds offer Bypass there, which
 * records onboarding as done (docs/agent-guide/onboarding.md).
 */
async function signIn(page: Page) {
  const bypass = page.getByRole('button', { name: 'Bypass' });
  const deadline = performance.now() + 180_000;
  while (performance.now() < deadline) {
    const path = new URL(page.url()).pathname;
    if (!/^\/app\/(login|signup|welcome|onboarding)/.test(path)) return;
    if (await bypass.isVisible()) await bypass.click();
    await wait(500);
  }
  throw new Error('timed out');
}

export async function openApp(
  browser: Browser,
  config: BenchConfig,
  seeded: Seeded,
  tabs: TabEntity[],
  options: { frameProbe: boolean } = { frameProbe: true }
) {
  const context = await browser.newContext({
    ignoreHTTPSErrors: true,
    viewport: VIEWPORT,
  });
  if (!options.frameProbe) {
    // Read by probe.js: no rAF loop, to see what the loop itself costs.
    await context.addInitScript(() => {
      Object.assign(window, { __desktopTabsBenchNoFrames: true });
    });
  }
  await context.addInitScript({ path: join(import.meta.dir, 'probe.js') });
  const page = await context.newPage();

  // Local stacks sign a persona in from `/app/login?email=`.
  await page.goto(
    `${config.origin}/app/login?email=${encodeURIComponent(seeded.user.email)}`
  );
  try {
    await signIn(page);
  } catch (error) {
    await page.screenshot({ path: join(config.outDir, 'login-failed.png') });
    throw new Error(
      `sign-in did not finish (at ${page.url()}); see login-failed.png`,
      { cause: error }
    );
  }

  // The app restores its saved tabs (as URLs) on load; save ours first, so
  // the page opens on tab 1 with the others ready to mount on first switch.
  await page.evaluate(({ key, value }) => localStorage.setItem(key, value), {
    key: `macro:desktop:tabs:${encodeURIComponent(seeded.user.userId)}`,
    value: JSON.stringify({
      version: 1,
      active: 0,
      tabs: tabs.map((tab) => ({
        title: tab.name,
        paneCount: 1,
        url: tab.route,
      })),
    }),
  });
  await page.goto(`${config.origin}/app${tabs[0].route}`);

  const cdp = await context.newCDPSession(page);
  await cdp.send('Performance.enable');
  const measured = new Measured(page, cdp, config.outDir);
  await measured.waitVisible(tabs[0]);
  return { context, measured };
}

/**
 * Switches to every tab once, so all are mounted (and then parked), with a
 * screenshot of each to check the run looked at the right content.
 */
export async function mountAll(
  measured: Measured,
  tabs: TabEntity[],
  outDir: string
) {
  for (let index = 1; index < tabs.length; index += 1) {
    await measured.switchTo(index + 1, tabs[index]);
    await wait(2_000);
    await measured.page.screenshot({
      path: join(outDir, `tab-${index + 1}.png`),
    });
  }
  await measured.switchTo(1, tabs[0]);
  await wait(2_000);
  await measured.page.screenshot({ path: join(outDir, 'tab-1.png') });
}

async function memoryGrowth(
  browser: Browser,
  config: BenchConfig,
  seeded: Seeded
): Promise<MemoryGrowthStep[]> {
  const tabs = [...seeded.tabs, ...seeded.extraTabs];
  const { context, measured } = await openApp(browser, config, seeded, tabs);
  const steps: MemoryGrowthStep[] = [];
  for (let open = 1; open <= tabs.length; open += 1) {
    // Cmd+9 is the last tab; with 8 tabs, 8 is still a plain number.
    if (open > 1) await measured.switchTo(open, tabs[open - 1]);
    await wait(SETTLE_MS);
    await measured.collectGarbage();
    const metrics = await measured.cdpMetrics();
    const totals = totalsByKind(measured.processes());
    const probe = await measured.probe();
    steps.push({
      openTabs: open,
      heapUsedBytes: metrics.JSHeapUsedSize,
      rendererPssBytes: totals.renderer.pssBytes,
      totalPssBytes: Object.values(totals).reduce(
        (sum, kind) => sum + kind.pssBytes,
        0
      ),
      totalRssBytes: Object.values(totals).reduce(
        (sum, kind) => sum + kind.rssBytes,
        0
      ),
      domNodes: probe.domNodes,
    });
    log(
      `memory growth: ${open} tabs, heap ${(metrics.JSHeapUsedSize / 2 ** 20).toFixed(0)} MB`
    );
  }
  await context.close();
  return steps;
}

/** Measures `work` (which runs for the phase): CPU, memory, CDP, probe. */
async function measurePhase(
  measured: Measured,
  load: BackgroundLoad,
  work: () => Promise<void>
): Promise<PhaseMetrics> {
  await measured.resetProbe();
  const loadBefore = { ...load.counts };
  const cdpBefore = await measured.cdpMetrics();
  const before = measured.processes();
  const startedAt = performance.now();

  await work();

  const wallSeconds = (performance.now() - startedAt) / 1000;
  const after = measured.processes();
  const cdpAfter = await measured.cdpMetrics();
  const probe = await measured.probe();
  // After the phase's numbers are read, so the forced GC isn't counted.
  await measured.collectGarbage();
  const retained = await measured.cdpMetrics();
  const cpu = cpuDelta(before, after);
  const totalCpu = Object.values(cpu).reduce((sum, value) => sum + value, 0);
  const totals = totalsByKind(after);
  const sum = (field: 'rssBytes' | 'pssBytes') =>
    Object.values(totals).reduce((total, kind) => total + kind[field], 0);
  const delta = (name: string) =>
    (cdpAfter[name] ?? 0) - (cdpBefore[name] ?? 0);

  return {
    wallSeconds,
    cpuSeconds: { total: totalCpu, ...cpu },
    cpuPercentOfOneCore: (totalCpu / wallSeconds) * 100,
    memory: {
      rssBytes: {
        total: sum('rssBytes'),
        renderer: totals.renderer.rssBytes,
        gpu: totals.gpu.rssBytes,
        browser: totals.browser.rssBytes,
      },
      pssBytes: {
        total: sum('pssBytes'),
        renderer: totals.renderer.pssBytes,
        gpu: totals.gpu.pssBytes,
        browser: totals.browser.pssBytes,
      },
      cgroupBytes: measured.cgroupBytes(after),
    },
    processes: {
      renderer: totals.renderer.processes,
      gpu: totals.gpu.processes,
      utility: totals.utility.processes,
      other: totals.other.processes,
    },
    heap: {
      usedBytes: cdpAfter.JSHeapUsedSize,
      totalBytes: cdpAfter.JSHeapTotalSize,
      retainedBytes: retained.JSHeapUsedSize,
    },
    cdp: {
      ScriptDuration: delta('ScriptDuration'),
      LayoutDuration: delta('LayoutDuration'),
      RecalcStyleDuration: delta('RecalcStyleDuration'),
      TaskDuration: delta('TaskDuration'),
    },
    longTasks: probe.longTasks,
    frames: {
      ...probe.frames,
      fps: probe.frames.count / wallSeconds,
    },
    domNodes: probe.domNodes,
    load: {
      posts: load.counts.posts - loadBefore.posts,
      prompts: load.counts.prompts - loadBefore.prompts,
      docEdits: load.counts.docEdits - loadBefore.docEdits,
      failures: load.counts.failures - loadBefore.failures,
    },
  };
}

/** Types into the quiet doc at the end of its first paragraph, ~7 keys/s. */
async function typeInQuietDoc(
  measured: Measured,
  tab: TabEntity,
  seconds: number
) {
  const { page } = measured;
  const paragraph = page
    .getByText(tab.marker, { exact: false })
    .filter({ visible: true })
    .first();
  await paragraph.click();
  await page.keyboard.press('End');
  const text = ' the quick brown fox jumps over the lazy dog.';
  const endAt = performance.now() + seconds * 1000;
  let index = 0;
  while (performance.now() < endAt) {
    await page.keyboard.type(text[index % text.length]);
    index += 1;
    await wait(140);
  }
}

/** Scrolls the active channel's history up and back down with the wheel. */
async function scrollActiveChannel(measured: Measured, seconds: number) {
  const { page } = measured;
  await page.mouse.move(VIEWPORT.width * 0.6, VIEWPORT.height * 0.5);
  const endAt = performance.now() + seconds * 1000;
  let step = 0;
  while (performance.now() < endAt) {
    // Ten seconds up, ten seconds down.
    const direction = Math.floor(step / 100) % 2 === 0 ? -1 : 1;
    await page.mouse.wheel(0, direction * 120);
    step += 1;
    await wait(100);
  }
}

export async function runBench(config: BenchConfig): Promise<Results> {
  const startedAt = new Date().toISOString();
  const loadAverageAtStart = loadAverage();
  const stack = new Stack(config.origin, config.modelEmulatorUrl);

  let seeded: Seeded;
  if (config.reuseSeed) {
    // Debugging the harness: skip seeding, with fresh tokens for its users.
    const saved = JSON.parse(readFileSync(config.reuseSeed, 'utf8')) as Seeded;
    seeded = {
      ...saved,
      user: await stack.login(saved.user.email),
      collaborator: await stack.login(saved.collaborator.email),
    };
  } else {
    log('seeding');
    seeded = await seed(stack, log);
  }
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
  const version = browser.version();
  log(`Chromium ${version}`);

  try {
    load.start();
    // Let the first prompts start streaming before anything is measured.
    await wait(SETTLE_MS);

    log('memory growth, 1..8 tabs');
    const growth = await memoryGrowth(browser, config, seeded);

    const { measured } = await openApp(browser, config, seeded, seeded.tabs);
    log('mounting all six tabs');
    await mountAll(measured, seeded.tabs, config.outDir);

    const phases: {
      name: string;
      description: string;
      samples: PhaseSample[];
    }[] = [
      {
        name: 'A background idle',
        description: 'Active tab is the quiet doc; nothing happens in it.',
        samples: [],
      },
      {
        name: 'B typing',
        description: 'Typing in the active quiet doc.',
        samples: [],
      },
      {
        name: 'B scrolling',
        description: 'Wheel-scrolling the active busy channel.',
        samples: [],
      },
      {
        name: 'C switching',
        description: `Cycling all six tabs with Ctrl/Cmd+1..6, ${config.switchCycles} cycles per repeat.`,
        samples: [],
      },
    ];
    const latencies: {
      from: number;
      to: number;
      repeat: number;
      ms: number;
    }[] = [];

    // Repeats interleave the phases, so a change in machine load hits all
    // phases alike instead of one phase's every sample.
    for (let repeat = 1; repeat <= config.repeats; repeat += 1) {
      log(`repeat ${repeat}/${config.repeats}: A background idle`);
      await measured.switchTo(1, seeded.tabs[0]);
      await wait(SETTLE_MS);
      phases[0].samples.push({
        repeat,
        metrics: await measurePhase(measured, load, () =>
          wait(config.phaseSeconds * 1000)
        ),
      });

      log(`repeat ${repeat}/${config.repeats}: B typing`);
      await wait(SETTLE_MS);
      phases[1].samples.push({
        repeat,
        metrics: await measurePhase(measured, load, () =>
          typeInQuietDoc(measured, seeded.tabs[0], config.phaseSeconds)
        ),
      });

      log(`repeat ${repeat}/${config.repeats}: B scrolling`);
      await measured.switchTo(2, seeded.tabs[1]);
      await wait(SETTLE_MS);
      phases[2].samples.push({
        repeat,
        metrics: await measurePhase(measured, load, () =>
          scrollActiveChannel(measured, config.phaseSeconds)
        ),
      });

      log(`repeat ${repeat}/${config.repeats}: C switching`);
      await measured.switchTo(1, seeded.tabs[0]);
      await wait(SETTLE_MS);
      phases[3].samples.push({
        repeat,
        metrics: await measurePhase(measured, load, async () => {
          let current = 0;
          for (let cycle = 0; cycle < config.switchCycles; cycle += 1) {
            for (let step = 1; step <= seeded.tabs.length; step += 1) {
              const target = (current + 1) % seeded.tabs.length;
              const ms = await measured.switchTo(
                target + 1,
                seeded.tabs[target]
              );
              latencies.push({ from: current + 1, to: target + 1, repeat, ms });
              current = target;
              await wait(SWITCH_GAP_MS);
            }
          }
        }),
      });
    }

    const results: Results = {
      label: config.label,
      startedAt,
      finishedAt: new Date().toISOString(),
      app: config.app,
      stack: config.stack,
      browser: { version, executable: config.chromium, headless: true },
      machine: {
        cpus: cpus().length,
        loadAverageAtStart,
        loadAverageAtEnd: loadAverage(),
      },
      config: {
        repeats: config.repeats,
        phaseSeconds: config.phaseSeconds,
        switchCycles: config.switchCycles,
        memoryMax: config.memoryMax,
        scenario: { ...SCENARIO },
      },
      phases: phases.map(
        (phase): PhaseResult => ({ ...phase, median: medianOf(phase.samples) })
      ),
      switchLatency: {
        samples: latencies,
        p50Ms: percentile(
          latencies.map((sample) => sample.ms),
          0.5
        ),
        p95Ms: percentile(
          latencies.map((sample) => sample.ms),
          0.95
        ),
        maxMs: Math.max(...latencies.map((sample) => sample.ms)),
      },
      memoryGrowth: growth,
    };
    writeFileSync(
      join(config.outDir, 'results.json'),
      `${JSON.stringify(results, null, 2)}\n`
    );
    writeFileSync(join(config.outDir, 'summary.md'), markdownSummary(results));
    log(`background load: ${JSON.stringify(load.counts)}`);
    return results;
  } finally {
    await load.stop();
    await browser.close();
  }
}
