// Per-thread CPU time of every Chromium process, from /proc/<pid>/task.
import { readdirSync, readFileSync } from 'node:fs';
import { type ProcessKind, sampleProcesses } from './processes';

const CLOCK_TICKS_PER_SECOND = 100;

export type ThreadSample = {
  pid: number;
  tid: number;
  kind: ProcessKind;
  name: string;
  cpuSeconds: number;
};

function read(path: string): string | undefined {
  try {
    return readFileSync(path, 'utf8');
  } catch {
    // The thread exited between listing and reading.
    return undefined;
  }
}

export function sampleThreads(): ThreadSample[] {
  const samples: ThreadSample[] = [];
  for (const process of sampleProcesses()) {
    let tasks: string[];
    try {
      tasks = readdirSync(`/proc/${process.pid}/task`);
    } catch {
      continue;
    }
    for (const task of tasks) {
      const stat = read(`/proc/${process.pid}/task/${task}/stat`);
      const comm = read(`/proc/${process.pid}/task/${task}/comm`);
      if (!stat || !comm) continue;
      const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ');
      samples.push({
        pid: process.pid,
        tid: Number(task),
        kind: process.kind,
        name: comm.trim(),
        cpuSeconds:
          (Number(fields[11]) + Number(fields[12])) / CLOCK_TICKS_PER_SECOND,
      });
    }
  }
  return samples;
}

/** A thread name with its instance number dropped (`ThreadPoolForeg` etc. stay). */
function family(name: string): string {
  return name.replace(/[\s_-]*\d+$/, '');
}

export type ThreadUse = {
  pid: number;
  kind: ProcessKind;
  name: string;
  threads: number;
  cpuSeconds: number;
};

/**
 * CPU seconds per process and thread family between two samples; threads
 * that started in between count from zero.
 */
export function threadDelta(
  before: ThreadSample[],
  after: ThreadSample[]
): ThreadUse[] {
  const start = new Map(
    before.map((sample) => [`${sample.pid}:${sample.tid}`, sample.cpuSeconds])
  );
  const byFamily = new Map<string, ThreadUse>();
  for (const sample of after) {
    const used =
      sample.cpuSeconds - (start.get(`${sample.pid}:${sample.tid}`) ?? 0);
    const key = `${sample.pid}:${family(sample.name)}`;
    const entry = byFamily.get(key) ?? {
      pid: sample.pid,
      kind: sample.kind,
      name: family(sample.name),
      threads: 0,
      cpuSeconds: 0,
    };
    entry.threads += 1;
    entry.cpuSeconds += used;
    byFamily.set(key, entry);
  }
  return [...byFamily.values()].sort((a, b) => b.cpuSeconds - a.cpuSeconds);
}
