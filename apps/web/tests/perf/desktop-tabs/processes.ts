// Per-process CPU time and memory of the measured Chromium, read from /proc.
// CPU time (not wall-clock percentages) is what the summary compares, since
// the benchmark machine is shared and its load moves wall-clock numbers.
import { readdirSync, readFileSync } from 'node:fs';

export type ProcessKind = 'browser' | 'renderer' | 'gpu' | 'utility' | 'other';

export type ProcessSample = {
  pid: number;
  kind: ProcessKind;
  /** utime + stime, seconds. */
  cpuSeconds: number;
  rssBytes: number;
  /** Proportional set size: shared pages split between their users. */
  pssBytes: number;
};

const CLOCK_TICKS_PER_SECOND = 100;

function read(path: string): string | undefined {
  try {
    return readFileSync(path, 'utf8');
  } catch {
    // The process exited between listing and reading.
    return undefined;
  }
}

// Zygote children rewrite their command line into one space-separated
// string, so the type is read from the whole line.
function kindOf(cmdline: string): ProcessKind {
  if (/^\S*crashpad_handler/.test(cmdline)) return 'other';
  const type = /--type=([\w-]+)/.exec(cmdline)?.[1];
  if (type === undefined) return 'browser';
  if (type === 'renderer') return 'renderer';
  if (type === 'gpu-process') return 'gpu';
  if (type === 'utility') return 'utility';
  return 'other';
}

/**
 * Every live Chromium process this process can see. The harness runs in its
 * own pid namespace, so that is the measured browser and nothing else.
 */
export function sampleProcesses(): ProcessSample[] {
  const samples: ProcessSample[] = [];
  for (const entry of readdirSync('/proc')) {
    const pid = Number(entry);
    if (!Number.isInteger(pid)) continue;

    const cmdline = read(`/proc/${pid}/cmdline`);
    if (!cmdline) continue;
    const args = cmdline.split('\0');
    if (!/chrom/i.test(args[0] ?? '')) continue;

    const stat = read(`/proc/${pid}/stat`);
    const status = read(`/proc/${pid}/status`);
    const rollup = read(`/proc/${pid}/smaps_rollup`);
    if (!stat || !status) continue;

    // Fields after the parenthesised command name; utime and stime are
    // fields 14 and 15 of the whole line.
    const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ');
    const ticks = Number(fields[11]) + Number(fields[12]);
    const rssKb = Number(/VmRSS:\s+(\d+)/.exec(status)?.[1] ?? 0);
    const pssKb = Number(/^Pss:\s+(\d+)/m.exec(rollup ?? '')?.[1] ?? 0);

    samples.push({
      pid,
      kind: kindOf(cmdline),
      cpuSeconds: ticks / CLOCK_TICKS_PER_SECOND,
      rssBytes: rssKb * 1024,
      pssBytes: pssKb * 1024,
    });
  }
  return samples;
}

export type KindTotals = Record<
  ProcessKind,
  { cpuSeconds: number; rssBytes: number; pssBytes: number; processes: number }
>;

function emptyTotals(): KindTotals {
  const zero = () => ({
    cpuSeconds: 0,
    rssBytes: 0,
    pssBytes: 0,
    processes: 0,
  });
  return {
    browser: zero(),
    renderer: zero(),
    gpu: zero(),
    utility: zero(),
    other: zero(),
  };
}

export function totalsByKind(samples: ProcessSample[]): KindTotals {
  const totals = emptyTotals();
  for (const sample of samples) {
    const total = totals[sample.kind];
    total.cpuSeconds += sample.cpuSeconds;
    total.rssBytes += sample.rssBytes;
    total.pssBytes += sample.pssBytes;
    total.processes += 1;
  }
  return totals;
}

/**
 * CPU seconds each kind used between two samples. A process that started in
 * between counts from zero; one that exited loses its last interval, which
 * the summary accepts (Chromium keeps its processes through a phase).
 */
export function cpuDelta(
  before: ProcessSample[],
  after: ProcessSample[]
): Record<ProcessKind, number> {
  const start = new Map(
    before.map((sample) => [sample.pid, sample.cpuSeconds])
  );
  const delta: Record<ProcessKind, number> = {
    browser: 0,
    renderer: 0,
    gpu: 0,
    utility: 0,
    other: 0,
  };
  for (const sample of after) {
    delta[sample.kind] += sample.cpuSeconds - (start.get(sample.pid) ?? 0);
  }
  return delta;
}

export function loadAverage(): number[] {
  return (read('/proc/loadavg') ?? '').split(' ').slice(0, 3).map(Number);
}
