// A Chromium trace of every process and thread (Tracing over the browser's
// CDP session), summarised per thread: CPU time of its tasks, self time by
// trace event name, and self time by JS function from the V8 CPU profiler.
import { writeFileSync } from 'node:fs';
import type { Browser } from '@playwright/test';

const CATEGORIES = [
  'toplevel',
  'devtools.timeline',
  'v8.execute',
  'disabled-by-default-v8.cpu_profiler',
  'blink.user_timing',
  'cc',
  'gpu',
  'viz',
];

type TraceEvent = {
  name: string;
  cat: string;
  ph: string;
  pid: number;
  tid: number;
  ts: number;
  dur?: number;
  tdur?: number;
  id?: string;
  args?: {
    name?: string;
    data?: {
      functionName?: string;
      url?: string;
      lineNumber?: number;
      columnNumber?: number;
      cpuProfile?: {
        nodes?: {
          id: number;
          parent?: number;
          callFrame: {
            functionName: string;
            url: string;
            lineNumber: number;
            columnNumber: number;
          };
        }[];
        samples?: number[];
      };
      timeDeltas?: number[];
    };
  };
};

export async function captureTrace(
  browser: Browser,
  seconds: number
): Promise<TraceEvent[]> {
  const cdp = await browser.newBrowserCDPSession();
  const done = new Promise<string>((resolve) => {
    cdp.on('Tracing.tracingComplete', (event) => resolve(event.stream ?? ''));
  });
  await cdp.send('Tracing.start', {
    traceConfig: {
      includedCategories: CATEGORIES,
      recordMode: 'recordAsMuchAsPossible',
    },
    transferMode: 'ReturnAsStream',
  });
  await new Promise((resolve) => setTimeout(resolve, seconds * 1000));
  await cdp.send('Tracing.end');
  const stream = await done;

  const parts: string[] = [];
  for (;;) {
    const chunk = await cdp.send('IO.read', { handle: stream, size: 1 << 22 });
    parts.push(
      chunk.base64Encoded
        ? Buffer.from(chunk.data, 'base64').toString('utf8')
        : chunk.data
    );
    if (chunk.eof) break;
  }
  await cdp.send('IO.close', { handle: stream });
  await cdp.detach();
  const text = parts.join('');
  const parsed = JSON.parse(text) as
    | { traceEvents: TraceEvent[] }
    | TraceEvent[];
  return Array.isArray(parsed) ? parsed : parsed.traceEvents;
}

export function saveTrace(path: string, events: TraceEvent[]) {
  writeFileSync(path, JSON.stringify({ traceEvents: events }));
}

export type ThreadTrace = {
  pid: number;
  tid: number;
  process: string;
  thread: string;
  /** Sum of top-level task CPU time (tdur, else wall dur), seconds. */
  taskCpuSeconds: number;
  /** Self time by trace event name, ms, largest first. */
  events: { name: string; selfMs: number; count: number }[];
  /** Self time by JS function from CPU profiler samples, ms. */
  functions: { name: string; selfMs: number }[];
  /**
   * Inclusive time of `FunctionCall` events (JS a task called: timers,
   * events, rAF, message handlers) by the function called, ms. CDP's
   * ScriptDuration counts these; microtask checkpoints outside them it
   * doesn't.
   */
  functionCalls: { name: string; totalMs: number; count: number }[];
  /** Top-level `RunMicrotasks` time, outside any FunctionCall, ms. */
  topLevelMicrotasksMs: number;
  /** Time with an app function (`src/`) anywhere on the stack, ms. */
  appFunctions: { name: string; totalMs: number }[];
  profiledMs: number;
};

const TOP = 25;

/** Names a bundled location by its source map, when there is one. */
export type Symbolicate = (
  url: string,
  line: number,
  column: number
) => string | undefined;

function addTo(map: Map<string, number>, key: string, ms: number) {
  map.set(key, (map.get(key) ?? 0) + ms);
}

function largest<T>(entries: T[], value: (entry: T) => number, count: number) {
  return entries.sort((a, b) => value(b) - value(a)).slice(0, count);
}

/** A called function's name, through the source maps when they know it. */
function calleeName(event: TraceEvent, symbolicate: Symbolicate): string {
  const data = event.args?.data;
  const original =
    data?.url &&
    symbolicate(
      data.url,
      (data.lineNumber ?? 1) - 1,
      (data.columnNumber ?? 1) - 1
    );
  if (original) return original;
  return `${data?.functionName || '(anonymous)'} ${data?.url?.split('/').at(-1) ?? ''}`;
}

/**
 * Task CPU, self time by event name, FunctionCall time by callee and
 * top-level microtask time of one thread's complete events. Self time is an
 * event's duration minus its direct children's, found by nesting on start
 * and end times.
 */
function summarizeThreadEvents(
  entry: ThreadTrace,
  list: TraceEvent[],
  symbolicate: Symbolicate
) {
  list.sort((a, b) => a.ts - b.ts || (b.dur ?? 0) - (a.dur ?? 0));
  const calls = new Map<string, { totalMs: number; count: number }>();
  const self = new Map<string, { selfMs: number; count: number }>();
  const stack: { end: number; name: string; childUs: number; us: number }[] =
    [];
  const close = (until: number) => {
    while (stack.length > 0 && stack[stack.length - 1].end <= until) {
      const done = stack.pop();
      if (!done) break;
      const total = self.get(done.name) ?? { selfMs: 0, count: 0 };
      total.selfMs += Math.max(0, done.us - done.childUs) / 1000;
      total.count += 1;
      self.set(done.name, total);
    }
  };

  for (const event of list) {
    close(event.ts);
    const us = event.dur ?? 0;
    const inCall = stack.some((open) => open.name === 'FunctionCall');
    if (stack.length === 0 && event.cat.includes('toplevel')) {
      entry.taskCpuSeconds += (event.tdur ?? us) / 1e6;
    }
    if (event.name === 'FunctionCall' && !inCall) {
      const name = calleeName(event, symbolicate);
      const call = calls.get(name) ?? { totalMs: 0, count: 0 };
      call.totalMs += us / 1000;
      call.count += 1;
      calls.set(name, call);
    }
    if (event.name === 'RunMicrotasks' && !inCall) {
      entry.topLevelMicrotasksMs += us / 1000;
    }
    const parent = stack[stack.length - 1];
    if (parent) parent.childUs += us;
    stack.push({ end: event.ts + us, name: event.name, childUs: 0, us });
  }
  close(Number.POSITIVE_INFINITY);

  entry.functionCalls = largest(
    [...calls].map(([name, call]) => ({ name, ...call })),
    (call) => call.totalMs,
    TOP
  );
  entry.events = largest(
    [...self].map(([name, total]) => ({ name, ...total })),
    (event) => event.selfMs,
    TOP
  );
}

type ProfileTotals = {
  /** Self time by function. */
  self: Map<string, number>;
  /** Time with each app frame anywhere on the stack. */
  app: Map<string, number>;
};

/**
 * CPU profiler samples by thread: a Profile event names the thread, its
 * chunks carry nodes, sampled node ids and the time since the previous
 * sample.
 */
function summarizeProfiles(
  events: TraceEvent[],
  symbolicate: Symbolicate
): Map<string, ProfileTotals> {
  const profileThread = new Map<string, string>();
  for (const event of events) {
    if (event.name === 'Profile' && event.id) {
      profileThread.set(
        `${event.pid}:${event.id}`,
        `${event.pid}:${event.tid}`
      );
    }
  }
  const nodeNames = new Map<string, string>();
  const nodeParents = new Map<string, number>();
  const byThread = new Map<string, ProfileTotals>();

  for (const event of events) {
    if (event.name !== 'ProfileChunk' || !event.id) continue;
    const threadKey =
      profileThread.get(`${event.pid}:${event.id}`) ??
      `${event.pid}:${event.tid}`;
    const prefix = `${threadKey}:${event.id}`;
    const profile = event.args?.data?.cpuProfile;
    for (const node of profile?.nodes ?? []) {
      const frame = node.callFrame;
      const where = frame.url
        ? ` ${frame.url.split('/').at(-1)}:${frame.lineNumber + 1}`
        : '';
      const original = frame.url
        ? symbolicate(frame.url, frame.lineNumber, frame.columnNumber)
        : undefined;
      nodeNames.set(
        `${prefix}:${node.id}`,
        original ?? `${frame.functionName || '(anonymous)'}${where}`
      );
      if (node.parent !== undefined) {
        nodeParents.set(`${prefix}:${node.id}`, node.parent);
      }
    }

    const totals = byThread.get(threadKey) ?? {
      self: new Map(),
      app: new Map(),
    };
    const deltas = event.args?.data?.timeDeltas ?? [];
    (profile?.samples ?? []).forEach((nodeId, index) => {
      const ms = (deltas[index] ?? 0) / 1000;
      addTo(
        totals.self,
        nodeNames.get(`${prefix}:${nodeId}`) ?? `node ${nodeId}`,
        ms
      );

      // Each app frame on the sampled stack, once per sample.
      const onStack = new Set<string>();
      let current: number | undefined = nodeId;
      while (current !== undefined) {
        const frame = nodeNames.get(`${prefix}:${current}`);
        if (frame?.includes(' src/')) onStack.add(frame);
        current = nodeParents.get(`${prefix}:${current}`);
      }
      for (const frame of onStack) addTo(totals.app, frame, ms);
    });
    byThread.set(threadKey, totals);
  }
  return byThread;
}

export function summarizeTrace(
  events: TraceEvent[],
  symbolicate: Symbolicate = () => undefined
): ThreadTrace[] {
  const processNames = new Map<number, string>();
  const threadNames = new Map<string, string>();
  const complete = new Map<string, TraceEvent[]>();
  for (const event of events) {
    const key = `${event.pid}:${event.tid}`;
    if (event.ph === 'M' && event.name === 'process_name') {
      processNames.set(event.pid, event.args?.name ?? '');
    }
    if (event.ph === 'M' && event.name === 'thread_name') {
      threadNames.set(key, event.args?.name ?? '');
    }
    if (event.ph === 'X' && event.dur !== undefined) {
      const list = complete.get(key) ?? [];
      list.push(event);
      complete.set(key, list);
    }
  }

  const threads = new Map<string, ThreadTrace>();
  const threadFor = (key: string): ThreadTrace => {
    const existing = threads.get(key);
    if (existing) return existing;
    const [pid, tid] = key.split(':').map(Number);
    const entry: ThreadTrace = {
      pid,
      tid,
      process: processNames.get(pid) ?? '',
      thread: threadNames.get(key) ?? '',
      taskCpuSeconds: 0,
      events: [],
      functions: [],
      appFunctions: [],
      functionCalls: [],
      topLevelMicrotasksMs: 0,
      profiledMs: 0,
    };
    threads.set(key, entry);
    return entry;
  };

  for (const [key, list] of complete) {
    summarizeThreadEvents(threadFor(key), list, symbolicate);
  }
  for (const [key, totals] of summarizeProfiles(events, symbolicate)) {
    const entry = threadFor(key);
    entry.profiledMs = [...totals.self.values()].reduce(
      (sum, ms) => sum + ms,
      0
    );
    entry.functions = largest(
      [...totals.self].map(([name, selfMs]) => ({ name, selfMs })),
      (fn) => fn.selfMs,
      TOP
    );
    entry.appFunctions = largest(
      [...totals.app].map(([name, totalMs]) => ({ name, totalMs })),
      (fn) => fn.totalMs,
      TOP * 2
    );
  }

  return [...threads.values()]
    .filter((entry) => entry.taskCpuSeconds > 0 || entry.profiledMs > 0)
    .sort((a, b) => b.taskCpuSeconds - a.taskCpuSeconds);
}
