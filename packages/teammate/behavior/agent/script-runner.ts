/**
 * A pool of warm persistent script-worker processes (`cli.ts exec-worker`).
 *
 * Each worker starts once with the agent's relayed environment (never its
 * credentials), loads `@macro-inc/teammate` and builds the agent's decorations
 * once, and then runs scripts one at a time over stdin/stdout with per-script
 * `wakeId`, `invocationId`, `traceparent`, and timeout isolation.
 *
 * Exclusive leasing keeps concurrent wakes isolated: if a script times out,
 * crashes, or triggers an unhandled error, only its worker's process group is
 * terminated and discarded. Idle workers are invalidated automatically when
 * workspace files that affect `built()` change (e.g. `capabilities/`,
 * `agent.json`, `config/roles.json`, authority, or owner time zone) and
 * recycled after `maxRuns` to keep Bun's ESM module cache bounded.
 */
import { type ChildProcess, spawn } from 'node:child_process';
import { readdir, stat } from 'node:fs/promises';
import { join } from 'node:path';
import type { Executed, ExecuteOptions } from '@macro-inc/muppet/core/code';
import { z } from 'zod';
import { stopGraceMs } from '../context/shell.ts';

/** Environment variable carrying the per-worker random framing nonce; worker deletes it before loading capabilities. */
export const workerNonceVariable = 'MUPPET_WORKER_NONCE';
/** The internal CLI subcommand that starts a warm script worker. */
export const workerCommand = 'exec-worker';

/** Builds the per-worker ready marker using its random framing nonce. */
export const workerReadyMarker = (nonce = ''): string =>
  `\u0000muppet-worker-ready-${nonce}\u0000`;

/** Builds the per-worker result marker using its random framing nonce. */
export const workerResultMarker = (nonce = ''): string =>
  `\u0000muppet-worker-result-${nonce}\u0000`;

const ExecutedSchema = z.union([
  z.object({
    kind: z.literal('succeeded'),
    output: z.unknown().optional(),
    logs: z.string(),
  }),
  z.object({
    kind: z.literal('failed'),
    error: z.string(),
    logs: z.string(),
    reason: z
      .enum(['type_errors', 'no_main', 'load_failed', 'threw'])
      .optional(),
  }),
]);

/** One script execution request sent to a worker on stdin as a JSON line. */
export const WorkerRequest = z.object({
  id: z.number(),
  source: z.string(),
  checked: z.string().optional(),
  wakeId: z.string().optional(),
  invocationId: z.string().optional(),
  traceparent: z.string().optional(),
});
export type WorkerRequest = z.infer<typeof WorkerRequest>;

/** One script execution reply printed by a worker on stdout after `workerResultMarker(nonce)`. */
export const WorkerReply = z.object({
  id: z.number(),
  executed: ExecutedSchema,
  /** True when the worker hit an unhandled error and is exiting after this reply. */
  fatal: z.boolean().optional(),
});
export type WorkerReply = z.infer<typeof WorkerReply>;

/** Formats a worker reply line for stdout. */
export const workerReplyLine = (reply: WorkerReply, nonce = ''): string =>
  `${workerResultMarker(nonce)}${JSON.stringify(reply)}\n`;

/** What running a script on the pool produced, including whether it timed out. */
export type ScriptRunResult = {
  readonly executed: Executed;
  readonly outcome: 'exited' | 'failed' | 'timed_out';
  readonly warm: boolean;
};

export type ScriptRunner = {
  /** Runs one script with exclusive use of a worker, within `timeoutMs`. */
  readonly run: (
    source: string,
    options: ExecuteOptions & {
      readonly timeoutMs: number;
      readonly checked?: string;
      readonly traceparent?: string;
    }
  ) => Promise<ScriptRunResult>;
  /** Starts one idle worker in the background if none is warm yet. */
  readonly warm: () => Promise<void>;
  /** Ends all idle, warming, and active workers cleanly (flushing telemetry). */
  readonly close: () => Promise<void>;
};

const defaultMaxRuns = 50;
const defaultMaxIdle = 2;
const defaultStartupTimeoutMs = 30_000;
/** Maximum stray stdout captured per script run before truncating to prevent OOM. */
export const maxStrayStdoutBytes = 64 * 1024;
const strayTruncatedNotice = '\n...[stdout truncated]';

const tail = (text: string): string => text.trim().slice(-500);

const signalGroup = (pid: number | undefined, signal: NodeJS.Signals): void => {
  if (pid === undefined) return;
  try {
    process.kill(-pid, signal);
  } catch {
    // Already exited.
  }
};

/**
 * Computes a fast mtime/size fingerprint for workspace files whose changes
 * require a fresh worker process (settings, roles, authority, time zone,
 * and agent-authored capabilities).
 */
export const workspaceFingerprint = async ({
  root,
  files,
  capabilitiesDirectory,
}: {
  readonly root: string;
  readonly files: readonly string[];
  readonly capabilitiesDirectory: string;
}): Promise<string> => {
  const statOne = async (path: string): Promise<string> => {
    try {
      const info = await stat(path);
      return `${path}:${Math.round(info.mtimeMs)}:${info.size}`;
    } catch {
      return `${path}:missing`;
    }
  };
  const walk = async (directory: string): Promise<string[]> => {
    let entries;
    try {
      entries = await readdir(directory, { withFileTypes: true });
    } catch {
      return [];
    }
    const sorted = entries
      .map((entry) => entry)
      .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
    const out: string[] = [];
    for (const entry of sorted) {
      if (entry.name === 'node_modules' || entry.name.startsWith('.')) continue;
      const full = join(directory, entry.name);
      if (entry.isDirectory()) out.push(...(await walk(full)));
      else out.push(await statOne(full));
    }
    return out;
  };
  const parts = await Promise.all([
    ...files.map(statOne),
    statOne(join(root, 'package.json')),
  ]);
  const capParts = await walk(capabilitiesDirectory);
  return [...parts, ...capParts].join('\n');
};

class WorkerExited extends Error {
  readonly code: number | null;
  readonly stdout: string;
  readonly stderr: string;
  constructor(code: number | null, stdout: string, stderr: string) {
    super(`worker exited (${code ?? 'error'})`);
    this.code = code;
    this.stdout = stdout;
    this.stderr = stderr;
  }
}

type ActiveRun = {
  readonly id: number;
  readonly resolve: (reply: {
    readonly reply: WorkerReply;
    readonly stray: string;
  }) => void;
  readonly reject: (error: WorkerExited) => void;
};

type WorkerHandle = {
  readonly child: ChildProcess;
  readonly fingerprint: string;
  readonly ready: Promise<void>;
  readonly exited: Promise<number | null>;
  runs: number;
  dead: boolean;
  /** Unscanned stdout tail (bounded to `marker.length - 1` while scanning for a marker). */
  pending: string;
  /** Bounded stray stdout accumulated for the active run. */
  stray: string;
  strayTruncated: boolean;
  stderr: string;
  active: ActiveRun | undefined;
  readonly currentStray: () => string;
  readonly resetBuffers: () => void;
  readonly kill: () => Promise<void>;
  readonly close: () => Promise<void>;
};

const parseReply = (text: string): WorkerReply | undefined => {
  try {
    const parsed = WorkerReply.safeParse(JSON.parse(text));
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
};

/** Appends stray script output into `handle.stray`, bounded to `maxStrayBytes`. */
const appendStray = (
  handle: WorkerHandle,
  text: string,
  maxStrayBytes: number
): void => {
  if (text === '' || handle.strayTruncated) return;
  const remaining = maxStrayBytes - handle.stray.length;
  if (text.length <= remaining) {
    handle.stray += text;
    return;
  }
  handle.stray += text.slice(0, Math.max(0, remaining)) + strayTruncatedNotice;
  handle.strayTruncated = true;
};

/** Starts one warm script worker process and wires its nonce-framed stdout/stderr protocol. */
const spawnWorker = ({
  argv,
  cwd,
  env,
  fingerprint,
  maxStrayBytes,
}: {
  readonly argv: readonly string[];
  readonly cwd: string;
  readonly env: Readonly<Record<string, string>>;
  readonly fingerprint: string;
  readonly maxStrayBytes: number;
}): WorkerHandle => {
  const nonce = crypto.randomUUID();
  const readyMarker = workerReadyMarker(nonce);
  const resultMarker = workerResultMarker(nonce);
  const [command = process.execPath, ...args] = argv;
  const child = spawn(command, args, {
    cwd,
    env: { ...env, [workerNonceVariable]: nonce },
    detached: true,
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  let isReady = false;
  let exitedSettled = false;
  const readyWait = Promise.withResolvers<void>();
  const exitedWait = Promise.withResolvers<number | null>();

  const handle: WorkerHandle = {
    child,
    fingerprint,
    ready: readyWait.promise,
    exited: exitedWait.promise,
    runs: 0,
    dead: false,
    pending: '',
    stray: '',
    strayTruncated: false,
    stderr: '',
    active: undefined,
    currentStray: () => {
      if (handle.strayTruncated) return handle.stray.trim();
      const combined = handle.stray + handle.pending;
      if (combined.length <= maxStrayBytes) return combined.trim();
      return (combined.slice(0, maxStrayBytes) + strayTruncatedNotice).trim();
    },
    resetBuffers: () => {
      handle.stray = '';
      handle.strayTruncated = false;
      handle.stderr = '';
    },
    kill: async () => {
      handle.dead = true;
      signalGroup(child.pid, 'SIGTERM');
      const grace = new Promise<'late'>((resolve) =>
        setTimeout(() => resolve('late'), stopGraceMs).unref()
      );
      if ((await Promise.race([handle.exited, grace])) === 'late') {
        signalGroup(child.pid, 'SIGKILL');
        await handle.exited;
      }
    },
    close: async () => {
      if (handle.dead) {
        await handle.exited;
        return;
      }
      handle.dead = true;
      child.stdin?.end();
      const grace = new Promise<'late'>((resolve) =>
        setTimeout(() => resolve('late'), stopGraceMs).unref()
      );
      if ((await Promise.race([handle.exited, grace])) === 'late') {
        signalGroup(child.pid, 'SIGKILL');
        await handle.exited;
      }
    },
  };

  // Prevent unhandled EPIPE if the child exits while writing.
  child.stdin?.on('error', () => undefined);

  const drainStdout = (): void => {
    if (!isReady) {
      const at = handle.pending.indexOf(readyMarker);
      if (at === -1) {
        // Retain only enough tail bytes to match a ready marker split across chunks.
        const keep = readyMarker.length - 1;
        if (handle.pending.length > keep)
          handle.pending = handle.pending.slice(-keep);
        return;
      }
      const newline = handle.pending.indexOf('\n', at + readyMarker.length);
      if (newline === -1) return;
      handle.pending = handle.pending.slice(newline + 1);
      isReady = true;
      readyWait.resolve();
    }
    const active = handle.active;
    if (active === undefined) {
      // Discard unexpected idle stdout safely (keeping tail for split markers isn't needed while idle).
      handle.pending = '';
      return;
    }
    const at = handle.pending.indexOf(resultMarker);
    if (at === -1) {
      // Flush everything guaranteed not to start a split result marker into bounded `stray`.
      const keep = resultMarker.length - 1;
      if (handle.pending.length > keep) {
        appendStray(
          handle,
          handle.pending.slice(0, handle.pending.length - keep),
          maxStrayBytes
        );
        handle.pending = handle.pending.slice(-keep);
      }
      return;
    }
    const newline = handle.pending.indexOf('\n', at + resultMarker.length);
    if (newline === -1) {
      // Keep the entire marker + JSON reply intact in `pending` until `\n`,
      // while flushing stray bytes before `at` so `pending` stays bounded.
      if (at > 0) {
        appendStray(handle, handle.pending.slice(0, at), maxStrayBytes);
        handle.pending = handle.pending.slice(at);
      }
      return;
    }
    appendStray(handle, handle.pending.slice(0, at), maxStrayBytes);
    const stray = handle.stray.trim();
    const json = handle.pending.slice(at + resultMarker.length, newline);
    handle.pending = handle.pending.slice(newline + 1);
    handle.stray = '';
    handle.strayTruncated = false;
    const reply = parseReply(json);
    if (reply === undefined || reply.id !== active.id) {
      handle.active = undefined;
      handle.dead = true;
      active.reject(
        new WorkerExited(
          null,
          stray,
          handle.stderr || 'worker sent an unreadable reply'
        )
      );
      void handle.kill();
      return;
    }
    handle.active = undefined;
    active.resolve({ reply, stray });
  };

  child.stdout?.setEncoding('utf8');
  child.stdout?.on('data', (chunk: string) => {
    handle.pending += chunk;
    drainStdout();
  });
  child.stderr?.setEncoding('utf8');
  child.stderr?.on('data', (chunk: string) => {
    // Keep only a bounded tail of stderr per run.
    handle.stderr = (handle.stderr + chunk).slice(-4_000);
  });

  const onExit = (code: number | null, errorMessage?: string): void => {
    if (exitedSettled) return;
    exitedSettled = true;
    handle.dead = true;
    const stderr =
      errorMessage === undefined
        ? handle.stderr
        : `${handle.stderr}\n${errorMessage}`.trim();
    if (!isReady)
      readyWait.reject(
        new Error(
          `the script worker exited (${code ?? 'error'}) before ready: ${tail(stderr)}`
        )
      );
    if (handle.active !== undefined) {
      const pending = handle.active;
      handle.active = undefined;
      pending.reject(new WorkerExited(code, handle.currentStray(), stderr));
    }
    exitedWait.resolve(code);
  };

  child.once('exit', (code) => onExit(code));
  child.once('error', (error) => onExit(null, error.message));

  return handle;
};

const isWritable = (worker: WorkerHandle): boolean =>
  !worker.dead &&
  worker.child.stdin !== null &&
  !worker.child.stdin.destroyed &&
  !worker.child.stdin.writableEnded;

/** Creates a warm script-worker pool. */
export const scriptRunner = ({
  argv,
  cwd,
  env,
  fingerprint,
  maxRuns = defaultMaxRuns,
  maxIdle = defaultMaxIdle,
  startupTimeoutMs = defaultStartupTimeoutMs,
  maxStrayBytes = maxStrayStdoutBytes,
}: {
  /** Argv to start one worker, e.g. `[bun, cli, 'exec-worker']`. */
  readonly argv: readonly string[];
  readonly cwd: string;
  /** Builds the baseline child environment (relayed URL/token, telemetry, launcher, never credentials). */
  readonly env: () => Promise<Readonly<Record<string, string>>>;
  /** Returns a string that changes whenever files read at worker startup change. */
  readonly fingerprint: () => Promise<string>;
  readonly maxRuns?: number;
  readonly maxIdle?: number;
  readonly startupTimeoutMs?: number;
  readonly maxStrayBytes?: number;
}): ScriptRunner => {
  const idle: WorkerHandle[] = [];
  const live = new Set<WorkerHandle>();
  let nextRequestId = 1;
  let closed = false;
  let warming: Promise<void> | undefined;
  let warmingWorker: WorkerHandle | undefined;

  const removeWorker = (worker: WorkerHandle): void => {
    live.delete(worker);
    const index = idle.indexOf(worker);
    if (index !== -1) idle.splice(index, 1);
    if (warmingWorker === worker) warmingWorker = undefined;
  };

  const startFresh = async (fp: string): Promise<WorkerHandle> => {
    if (closed) throw new Error('the script runner is closed');
    const environment = await env();
    if (closed) throw new Error('the script runner is closed');
    const worker = spawnWorker({
      argv,
      cwd,
      env: environment,
      fingerprint: fp,
      maxStrayBytes,
    });
    live.add(worker);
    worker.exited.then(() => removeWorker(worker));
    return worker;
  };

  const waitReady = async (
    worker: WorkerHandle,
    timeoutMs: number
  ): Promise<void> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await Promise.race([
        worker.ready,
        new Promise<never>((_, reject) => {
          timer = setTimeout(() => {
            void worker.kill();
            reject(
              new Error(`the script worker did not start within ${timeoutMs}ms`)
            );
          }, timeoutMs);
        }),
      ]);
    } finally {
      clearTimeout(timer);
    }
  };

  const acquire = async (
    timeoutMs: number
  ): Promise<{ readonly worker: WorkerHandle; readonly warm: boolean }> => {
    if (closed) throw new Error('the script runner is closed');
    const fp = await fingerprint();
    if (closed) throw new Error('the script runner is closed');
    while (idle.length > 0) {
      const candidate = idle.pop();
      if (candidate === undefined) break;
      if (!isWritable(candidate)) continue;
      if (candidate.fingerprint !== fp || candidate.runs >= maxRuns) {
        void candidate.close();
        continue;
      }
      return { worker: candidate, warm: true };
    }
    if (warmingWorker !== undefined) {
      const claimed = warmingWorker;
      warmingWorker = undefined;
      if (!claimed.dead && claimed.fingerprint === fp) {
        await waitReady(claimed, Math.min(startupTimeoutMs, timeoutMs));
        if (closed) {
          void claimed.close();
          throw new Error('the script runner is closed');
        }
        if (isWritable(claimed)) return { worker: claimed, warm: true };
      } else {
        void claimed.close();
      }
    }
    const worker = await startFresh(fp);
    await waitReady(worker, Math.min(startupTimeoutMs, timeoutMs));
    if (closed) {
      void worker.close();
      throw new Error('the script runner is closed');
    }
    return { worker, warm: false };
  };

  const release = (worker: WorkerHandle): void => {
    if (
      closed ||
      !isWritable(worker) ||
      worker.runs >= maxRuns ||
      idle.length >= maxIdle
    ) {
      void worker.close();
      return;
    }
    worker.resetBuffers();
    idle.push(worker);
  };

  return {
    warm: () => {
      if (closed || idle.length > 0 || warmingWorker !== undefined)
        return Promise.resolve();
      warming ??= (async () => {
        const fp = await fingerprint();
        if (closed || idle.length > 0 || warmingWorker !== undefined) return;
        const worker = await startFresh(fp);
        warmingWorker = worker;
        await waitReady(worker, startupTimeoutMs);
        // Only park if not already claimed by a concurrent `run()`.
        if (warmingWorker !== worker) return;
        warmingWorker = undefined;
        if (closed || !isWritable(worker) || idle.length >= maxIdle) {
          await worker.close();
          return;
        }
        idle.push(worker);
      })()
        .catch(() => undefined)
        .finally(() => {
          warming = undefined;
        });
      return warming;
    },

    run: async (
      source,
      { timeoutMs, wakeId, invocationId, checked, traceparent }
    ) => {
      const startedAt = performance.now();
      const acquireWritable = async (): Promise<{
        readonly worker: WorkerHandle;
        readonly warm: boolean;
      }> => {
        const first = await acquire(timeoutMs);
        if (isWritable(first.worker)) return first;
        // An idle/warming worker died right on handoff: retry once with a fresh worker.
        if (first.warm) {
          const remaining = Math.round(
            timeoutMs - (performance.now() - startedAt)
          );
          if (remaining <= 0)
            throw new Error(`the script was stopped after ${timeoutMs}ms`);
          const retry = await acquire(remaining);
          if (isWritable(retry.worker)) return retry;
          return retry;
        }
        return first;
      };

      let acquired: { readonly worker: WorkerHandle; readonly warm: boolean };
      try {
        acquired = await acquireWritable();
      } catch (error) {
        const elapsed = performance.now() - startedAt;
        if (elapsed >= timeoutMs)
          return {
            executed: {
              kind: 'failed',
              error: `the script was stopped after ${timeoutMs}ms`,
              logs: '',
            },
            outcome: 'timed_out',
            warm: false,
          };
        return {
          executed: {
            kind: 'failed',
            error: error instanceof Error ? error.message : String(error),
            logs: '',
          },
          outcome: 'failed',
          warm: false,
        };
      }

      const { worker, warm } = acquired;
      const left = Math.round(timeoutMs - (performance.now() - startedAt));
      if (left <= 0) {
        release(worker);
        return {
          executed: {
            kind: 'failed',
            error: `the script was stopped after ${timeoutMs}ms`,
            logs: '',
          },
          outcome: 'timed_out',
          warm,
        };
      }

      if (!isWritable(worker)) {
        const code = await worker.exited;
        return {
          executed: {
            kind: 'failed',
            error: `the script process exited ${code ?? 'error'} without a result: ${tail(worker.stderr)}`,
            logs: worker.currentStray(),
          },
          outcome: 'failed',
          warm,
        };
      }

      const id = nextRequestId++;
      worker.resetBuffers();
      worker.pending = '';
      worker.runs += 1;

      const request: WorkerRequest = {
        id,
        source,
        ...(checked === undefined ? {} : { checked }),
        ...(wakeId === undefined ? {} : { wakeId }),
        ...(invocationId === undefined ? {} : { invocationId }),
        ...(traceparent === undefined ? {} : { traceparent }),
      };

      const pending = Promise.withResolvers<{
        readonly reply: WorkerReply;
        readonly stray: string;
      }>();
      worker.active = {
        id,
        resolve: pending.resolve,
        reject: pending.reject,
      };

      let timedOut = false;
      const timer = setTimeout(() => {
        timedOut = true;
        const stray = worker.currentStray();
        worker.active = undefined;
        void worker.kill();
        pending.reject(new WorkerExited(null, stray, ''));
      }, left);

      // Fail fast if the worker exited between checking writability and writing.
      if (!isWritable(worker)) {
        clearTimeout(timer);
        worker.active = undefined;
        const code = await worker.exited;
        return {
          executed: {
            kind: 'failed',
            error: `the script process exited ${code ?? 'error'} without a result: ${tail(worker.stderr)}`,
            logs: worker.currentStray(),
          },
          outcome: 'failed',
          warm,
        };
      }
      worker.child.stdin?.write(`${JSON.stringify(request)}\n`);

      try {
        const { reply, stray } = await pending.promise;
        clearTimeout(timer);
        if (reply.fatal === true) void worker.close();
        else release(worker);
        const logs = [reply.executed.logs, stray]
          .filter((text) => text !== '')
          .join('\n');
        const executed: Executed =
          reply.executed.kind === 'succeeded'
            ? { kind: 'succeeded', output: reply.executed.output, logs }
            : { ...reply.executed, logs };
        return {
          executed,
          outcome: executed.kind === 'succeeded' ? 'exited' : 'failed',
          warm,
        };
      } catch (failure) {
        clearTimeout(timer);
        const exited = failure instanceof WorkerExited ? failure : undefined;
        if (timedOut) {
          return {
            executed: {
              kind: 'failed',
              error: `the script was stopped after ${timeoutMs}ms`,
              logs: exited?.stdout ?? '',
            },
            outcome: 'timed_out',
            warm,
          };
        }
        return {
          executed: {
            kind: 'failed',
            error: `the script process exited ${exited?.code ?? 'error'} without a result: ${tail(exited?.stderr ?? '')}`,
            logs: exited?.stdout ?? '',
          },
          outcome: 'failed',
          warm,
        };
      }
    },

    close: async () => {
      closed = true;
      idle.length = 0;
      warmingWorker = undefined;
      const all = [...live];
      await Promise.all(
        all.map((worker) =>
          worker.active !== undefined ? worker.kill() : worker.close()
        )
      );
    },
  };
};
