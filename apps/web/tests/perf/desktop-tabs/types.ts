export type PhaseMetrics = {
  wallSeconds: number;
  cpuSeconds: {
    total: number;
    renderer: number;
    gpu: number;
    browser: number;
    utility: number;
    other: number;
  };
  cpuPercentOfOneCore: number;
  memory: {
    rssBytes: { total: number; renderer: number; gpu: number; browser: number };
    pssBytes: { total: number; renderer: number; gpu: number; browser: number };
    /** The run's systemd scope (Chromium plus the harness) memory.current at the phase's end. */
    cgroupBytes: number;
  };
  /** How many Chromium processes of each kind ran at the phase's end. */
  processes: { renderer: number; gpu: number; utility: number; other: number };
  /** JS heap at the phase's end, and what a forced GC then left. */
  heap: { usedBytes: number; totalBytes: number; retainedBytes: number };
  /** Deltas of CDP Performance.getMetrics durations, seconds. */
  cdp: {
    ScriptDuration: number;
    LayoutDuration: number;
    RecalcStyleDuration: number;
    TaskDuration: number;
  };
  longTasks: { count: number; totalMs: number };
  frames: { count: number; fps: number; dropped: number; longestGapMs: number };
  domNodes: number;
  /** What the background load did during the phase. */
  load: { posts: number; prompts: number; docEdits: number; failures: number };
};

export type PhaseSample = { repeat: number; metrics: PhaseMetrics };

export type PhaseResult = {
  name: string;
  description: string;
  samples: PhaseSample[];
  median: Record<string, number>;
};

export type MemoryGrowthStep = {
  openTabs: number;
  heapUsedBytes: number;
  rendererPssBytes: number;
  totalPssBytes: number;
  totalRssBytes: number;
  domNodes: number;
};

export type Results = {
  label: string;
  startedAt: string;
  finishedAt: string;
  app: { dir: string; commit: string; branch: string };
  stack: { instance: string; origin: string; commit: string };
  browser: { version: string; executable: string; headless: boolean };
  machine: {
    cpus: number;
    loadAverageAtStart: number[];
    loadAverageAtEnd: number[];
  };
  config: {
    repeats: number;
    phaseSeconds: number;
    switchCycles: number;
    memoryMax: string;
    scenario: Record<string, number>;
  };
  phases: PhaseResult[];
  switchLatency?: {
    samples: { from: number; to: number; repeat: number; ms: number }[];
    p50Ms: number;
    p95Ms: number;
    maxMs: number;
  };
  memoryGrowth: MemoryGrowthStep[];
};
