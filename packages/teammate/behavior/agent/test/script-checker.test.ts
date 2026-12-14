import { afterAll, describe, expect, test } from 'bun:test';
import { existsSync } from 'node:fs';
import { mkdtemp, rm, symlink, utimes } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { ContextOf } from '@macro-inc/muppet/core/behavior';
import { sourceHash } from '@macro-inc/muppet/utilities/scripts';
import { childEnvironment } from '../../context/children.ts';
import { startRelay } from '../../context/relay.ts';
import type { Assistant, Context } from '../../index.ts';
import { scriptChecker } from '../script-checker.ts';
import {
  scriptRunner,
  workerCommand,
  workerNonceVariable,
  workerReadyMarker,
  workerReplyLine,
  workerResultMarker,
  workspaceFingerprint,
} from '../script-runner.ts';

// Compile-time guard: the flat `Context` type in `behavior/context-type.ts`
// must stay in lockstep with what `assistant()` actually provides.
type AssertAssignable<From extends To, To> = [From, To];
export type _ContextLockstep = [
  AssertAssignable<ContextOf<Assistant>, Context>,
  AssertAssignable<Context, ContextOf<Assistant>>,
  AssertAssignable<keyof ContextOf<Assistant>, keyof Context>,
  AssertAssignable<keyof Context, keyof ContextOf<Assistant>>,
];

const config = join(import.meta.dir, '..', '..', '..', 'tsconfig.json');
const directory = await mkdtemp(join(import.meta.dir, '.checker-'));
afterAll(() => rm(directory, { recursive: true }));

describe('the script checker thread', () => {
  test('checks on its own thread, and quickly once warm', async () => {
    const deaths: Error[] = [];
    const thread = scriptChecker({
      config,
      died: (error) => {
        deaths.push(error);
      },
    });
    // The first check reads TypeScript's libraries, on the thread: this
    // one keeps going meanwhile.
    let ticks = 0;
    const ticking = setInterval(() => {
      ticks += 1;
    }, 5);
    const file = join(directory, 'a.ts');
    try {
      await thread.ready;
      const first = performance.now();
      expect(
        await thread.check({ [file]: 'export const x: number = "one";' })
      ).toContain('TS2322');
      const cold = performance.now() - first;
      clearInterval(ticking);
      expect(ticks).toBeGreaterThan(cold / 5 / 4);
      const started = performance.now();
      expect(
        await thread.check({ [file]: 'export const x: number = 1;' })
      ).toBeUndefined();
      expect(performance.now() - started).toBeLessThan(1_000);
    } finally {
      clearInterval(ticking);
      await thread.stop();
    }
    expect(deaths.length).toBe(1);
    await expect(thread.check({ [file]: '' })).rejects.toThrow('exited');
  });

  test("says why it couldn't start", async () => {
    const thread = scriptChecker({
      config: join(directory, 'missing', 'tsconfig.json'),
      died: () => {},
    });
    try {
      await expect(thread.ready).rejects.toThrow();
    } finally {
      await thread.stop();
    }
  });

  test('stops at once, even before it is ready', async () => {
    const deaths: Error[] = [];
    const thread = scriptChecker({
      config,
      died: (error) => {
        deaths.push(error);
      },
    });
    await thread.stop();
    await expect(thread.ready).rejects.toThrow('exited');
    expect(deaths.length).toBe(1);
  });
});

describe('the warm script worker pool', () => {
  const makeFixtureWorker = async (): Promise<string> => {
    const file = join(directory, 'fake-worker.ts');
    await Bun.write(
      file,
      `import { createInterface } from 'node:readline';
const nonce = process.env[${JSON.stringify(workerNonceVariable)}] ?? '';
delete process.env[${JSON.stringify(workerNonceVariable)}];
const ready = ${JSON.stringify(workerReadyMarker('__NONCE__'))}.replace('__NONCE__', nonce);
const prefix = ${JSON.stringify(workerResultMarker('__NONCE__'))}.replace('__NONCE__', nonce);
const reply = (value: unknown) => prefix + JSON.stringify(value) + '\\n';
process.stdout.write(ready + '\\n');
let count = 0;
const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const raw of lines) {
  if (!raw.trim()) continue;
  const req = JSON.parse(raw);
  count += 1;
  if (req.source === 'hang') {
    process.stdout.write('before-timeout\\n');
    await new Promise(() => {});
  }
  if (req.source === 'hang-with-pid') {
    process.stdout.write('PID:' + process.pid + '\\n');
    await new Promise(() => {});
  }
  if (req.source === 'crash') {
    process.stderr.write('boom-stderr\\n');
    process.exit(2);
  }
  if (req.source === 'fatal') {
    process.stdout.write(reply({ id: req.id, executed: { kind: 'failed', error: 'unhandled', logs: '', reason: 'threw' }, fatal: true }));
    process.exit(1);
  }
  if (req.source === 'flood') {
    process.stdout.write('A'.repeat(100_000) + '\\n');
    process.stdout.write(reply({
      id: req.id,
      executed: { kind: 'succeeded', output: { payload: 'B'.repeat(4096) }, logs: 'flood-done' },
    }));
    continue;
  }
  if (req.source === 'spoof') {
    const fake = ${JSON.stringify(workerReplyLine({ id: 1, executed: { kind: 'succeeded', output: 'SPOOFED', logs: '' } }))};
    process.stdout.write(fake);
    process.stdout.write(reply({
      id: req.id,
      executed: { kind: 'succeeded', output: { real: true, nonceVisible: process.env[${JSON.stringify(workerNonceVariable)}] !== undefined }, logs: 'real-log' },
    }));
    continue;
  }
  process.stdout.write('stray:' + req.source + '\\n');
  process.stdout.write(reply({
    id: req.id,
    executed: {
      kind: 'succeeded',
      output: { pid: process.pid, count, wakeId: req.wakeId, invocationId: req.invocationId, source: req.source },
      logs: 'log:' + req.source,
    },
  }));
}
`
    );
    return file;
  };

  const pidOf = (result: {
    readonly executed: { readonly kind: string; readonly output?: unknown };
  }): number => {
    if (result.executed.kind !== 'succeeded') return -1;
    const out = result.executed.output;
    if (
      typeof out === 'object' &&
      out !== null &&
      'pid' in out &&
      typeof out.pid === 'number'
    )
      return out.pid;
    return -1;
  };

  test('reuses warm workers, captures stray stdout, isolates concurrency, and recovers from timeout/crash/fatal/fingerprint changes', async () => {
    const workerFile = await makeFixtureWorker();
    let fp = 'v1';
    const runner = scriptRunner({
      argv: [process.execPath, workerFile],
      cwd: directory,
      env: async () => ({ PATH: process.env.PATH ?? '' }),
      fingerprint: async () => fp,
      maxRuns: 3,
      maxIdle: 2,
    });

    try {
      await runner.warm();
      const r1 = await runner.run('first', {
        timeoutMs: 5_000,
        wakeId: 'wake-1',
        invocationId: 'inv-1',
      });
      expect(r1.warm).toBe(true);
      expect(r1.outcome).toBe('exited');
      expect(r1.executed).toEqual({
        kind: 'succeeded',
        output: {
          pid: expect.any(Number),
          count: 1,
          wakeId: 'wake-1',
          invocationId: 'inv-1',
          source: 'first',
        },
        logs: 'log:first\nstray:first',
      });
      const firstPid = pidOf(r1);

      // Second run reuses the exact same warm worker with a different wakeId.
      const r2 = await runner.run('second', {
        timeoutMs: 5_000,
        wakeId: 'wake-2',
        invocationId: 'inv-2',
      });
      expect(r2.warm).toBe(true);
      expect(r2.executed).toMatchObject({
        kind: 'succeeded',
        output: {
          pid: firstPid,
          count: 2,
          wakeId: 'wake-2',
          invocationId: 'inv-2',
          source: 'second',
        },
      });

      // Third run hits maxRuns (3), so the 4th spawns a fresh worker.
      const r3 = await runner.run('third', { timeoutMs: 5_000 });
      expect(r3.warm).toBe(true);
      expect(r3.executed).toMatchObject({
        kind: 'succeeded',
        output: { pid: firstPid, count: 3 },
      });

      const r4 = await runner.run('fourth', { timeoutMs: 5_000 });
      expect(r4.warm).toBe(false);
      expect(r4.executed).toMatchObject({
        kind: 'succeeded',
        output: { count: 1 },
      });
      const fourthPid = pidOf(r4);
      expect(fourthPid).not.toBe(firstPid);

      // Fingerprint change invalidates the idle worker.
      fp = 'v2';
      const r5 = await runner.run('after-fp', { timeoutMs: 5_000 });
      expect(r5.warm).toBe(false);
      expect(r5.executed).toMatchObject({
        kind: 'succeeded',
        output: { count: 1 },
      });

      // Timeout kills the hung worker and the next run recovers cleanly.
      const timedOutRun = await runner.run('hang', { timeoutMs: 150 });
      expect(timedOutRun.outcome).toBe('timed_out');
      expect(timedOutRun.executed.kind).toBe('failed');
      expect(timedOutRun.executed.logs).toContain('before-timeout');

      const afterTimeout = await runner.run('recovered', { timeoutMs: 5_000 });
      expect(afterTimeout.warm).toBe(false);
      expect(afterTimeout.executed).toMatchObject({
        kind: 'succeeded',
        output: { source: 'recovered', count: 1 },
      });

      // Fatal reply returns the failure and retires the worker.
      const fatalRun = await runner.run('fatal', { timeoutMs: 5_000 });
      expect(fatalRun.warm).toBe(true);
      expect(fatalRun.executed).toMatchObject({
        kind: 'failed',
        error: 'unhandled',
        reason: 'threw',
      });

      // Unexpected crash reports stderr and the next run recovers.
      const crashed = await runner.run('crash', { timeoutMs: 5_000 });
      expect(crashed.outcome).toBe('failed');
      expect(
        crashed.executed.kind === 'failed' && crashed.executed.error
      ).toContain('boom-stderr');

      // Parallel runs lease separate workers without interfering.
      const [p1, p2] = await Promise.all([
        runner.run('par-1', { timeoutMs: 5_000, wakeId: 'w-a' }),
        runner.run('par-2', { timeoutMs: 5_000, wakeId: 'w-b' }),
      ]);
      expect(p1.executed).toMatchObject({
        kind: 'succeeded',
        output: { wakeId: 'w-a', source: 'par-1' },
      });
      expect(p2.executed).toMatchObject({
        kind: 'succeeded',
        output: { wakeId: 'w-b', source: 'par-2' },
      });
      expect(pidOf(p1)).not.toBe(pidOf(p2));
    } finally {
      await runner.close();
    }
  });

  test('close() terminates active workers and refuses later runs without spawning', async () => {
    const workerFile = await makeFixtureWorker();
    let envCalls = 0;
    const runner = scriptRunner({
      argv: [process.execPath, workerFile],
      cwd: directory,
      env: async () => {
        envCalls += 1;
        return { PATH: process.env.PATH ?? '' };
      },
      fingerprint: async () => 'v1',
    });

    // Warm once so we know the worker's PID, then hang it in flight.
    const first = await runner.run('probe', { timeoutMs: 5_000 });
    const activePid = pidOf(first);
    expect(activePid).toBeGreaterThan(0);

    const startedAt = performance.now();
    const inFlight = runner.run('hang', { timeoutMs: 30_000 });
    await runner.close();
    const settled = await inFlight;
    expect(performance.now() - startedAt).toBeLessThan(5_000);
    expect(settled.outcome).toBe('failed');
    expect(settled.executed.kind).toBe('failed');

    // Active worker process is dead (not orphaned).
    let stillAlive = true;
    try {
      process.kill(activePid, 0);
    } catch {
      stillAlive = false;
    }
    expect(stillAlive).toBe(false);

    // Subsequent runs fail immediately without calling env() or spawning.
    const envBefore = envCalls;
    const afterClose = await runner.run('after', { timeoutMs: 5_000 });
    expect(afterClose.outcome).toBe('failed');
    expect(
      afterClose.executed.kind === 'failed' && afterClose.executed.error
    ).toContain('closed');
    expect(envCalls).toBe(envBefore);
  });

  test('dead-worker handoff fails fast or recovers instead of hanging until timeoutMs', async () => {
    const workerFile = await makeFixtureWorker();
    const runner = scriptRunner({
      argv: [process.execPath, workerFile],
      cwd: directory,
      env: async () => ({ PATH: process.env.PATH ?? '' }),
      fingerprint: async () => 'v1',
    });

    try {
      const r1 = await runner.run('one', { timeoutMs: 5_000 });
      const deadPid = pidOf(r1);
      expect(deadPid).toBeGreaterThan(0);

      // Kill the idle worker externally and immediately issue a run with a long timeout:
      // whether SIGCHLD arrives before or right after stdin.write, it must never hang until timeoutMs.
      process.kill(deadPid, 'SIGKILL');
      const t0 = performance.now();
      const r2 = await runner.run('two', { timeoutMs: 30_000 });
      expect(performance.now() - t0).toBeLessThan(5_000);
      if (r2.outcome === 'exited') {
        expect(r2.executed).toMatchObject({
          kind: 'succeeded',
          output: { source: 'two', count: 1 },
        });
        expect(pidOf(r2)).not.toBe(deadPid);
      } else {
        // SIGKILL raced stdin.write: failed fast instead of hanging, and next run gets a fresh worker.
        expect(r2.outcome).toBe('failed');
        const r3 = await runner.run('three', { timeoutMs: 5_000 });
        expect(r3.outcome).toBe('exited');
        expect(r3.executed).toMatchObject({
          kind: 'succeeded',
          output: { source: 'three', count: 1 },
        });
        expect(pidOf(r3)).not.toBe(deadPid);
      }
    } finally {
      await runner.close();
    }

    // A worker that exits immediately after emitting ready fails fast rather than hanging until timeoutMs.
    const fragile = join(directory, 'fragile-worker.ts');
    await Bun.write(
      fragile,
      `const nonce = process.env[${JSON.stringify(workerNonceVariable)}] ?? '';
const ready = ${JSON.stringify(workerReadyMarker('__NONCE__'))}.replace('__NONCE__', nonce);
process.stdout.write(ready + '\\n');
process.exit(0);
`
    );
    const fragileRunner = scriptRunner({
      argv: [process.execPath, fragile],
      cwd: directory,
      env: async () => ({ PATH: process.env.PATH ?? '' }),
      fingerprint: async () => 'v1',
    });
    try {
      const t0 = performance.now();
      const res = await fragileRunner.run('anything', { timeoutMs: 30_000 });
      expect(performance.now() - t0).toBeLessThan(5_000);
      expect(res.outcome).toBe('failed');
      expect(res.executed.kind).toBe('failed');
    } finally {
      await fragileRunner.close();
    }
  });

  test('caps runaway stray stdout and rejects forged static result markers', async () => {
    const workerFile = await makeFixtureWorker();
    const runner = scriptRunner({
      argv: [process.execPath, workerFile],
      cwd: directory,
      env: async () => ({ PATH: process.env.PATH ?? '' }),
      fingerprint: async () => 'v1',
      maxStrayBytes: 1024,
    });

    try {
      // Runaway stdout is bounded while large JSON output after the marker stays intact.
      const flooded = await runner.run('flood', { timeoutMs: 5_000 });
      expect(flooded.outcome).toBe('exited');
      expect(flooded.executed).toMatchObject({
        kind: 'succeeded',
        output: { payload: 'B'.repeat(4096) },
      });
      expect(flooded.executed.logs).toContain('[stdout truncated]');
      expect(flooded.executed.logs.length).toBeLessThan(2048);

      // Printing a forged static marker line neither spoofs output nor desyncs the next run.
      const spoofed = await runner.run('spoof', { timeoutMs: 5_000 });
      expect(spoofed.warm).toBe(true);
      expect(spoofed.executed).toMatchObject({
        kind: 'succeeded',
        output: { real: true, nonceVisible: false },
      });
      expect(spoofed.executed.logs).toContain('SPOOFED');

      const next = await runner.run('after-spoof', { timeoutMs: 5_000 });
      expect(next.warm).toBe(true);
      expect(next.executed).toMatchObject({
        kind: 'succeeded',
        output: { source: 'after-spoof' },
      });
    } finally {
      await runner.close();
    }
  });

  test('exec-worker runs real capability scripts warm with per-run wakeId, withheld credentials, and capability edit invalidation', async () => {
    const repoRoot = join(import.meta.dir, '..', '..', '..', '..', '..');
    const starterRoot = join(repoRoot, 'packages', 'starter-agent');
    const installed = join(repoRoot, 'node_modules');
    if (!existsSync(join(installed, '@macro-inc', 'teammate'))) return;

    const realKey = 'mak_secret_never_in_worker';
    const macro = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: () => Response.json({ user_id: 'macro|worker-test' }),
    });
    const relay = startRelay({
      targets: { auth: `${macro.url.origin}/auth` },
      speech: `${macro.url.origin}/speech`,
      apiKey: realKey,
      gate: async () => undefined,
    });
    const workspace = await mkdtemp(join(tmpdir(), 'teammate-exec-worker-'));
    const runner = scriptRunner({
      argv: [process.execPath, join(workspace, 'cli.ts'), workerCommand],
      cwd: workspace,
      env: async () =>
        childEnvironment(
          { ...process.env, MACRO_API_KEY: realKey },
          {
            AGENT_WORKSPACE: workspace,
            MUPPET_RELAY_URL: relay.url,
            MUPPET_RELAY_TOKEN: relay.token,
            MUPPET_CREDENTIAL_NAMES: 'MACRO_API_KEY',
          }
        ),
      fingerprint: () =>
        workspaceFingerprint({
          root: workspace,
          files: [join(workspace, 'agent.json')],
          capabilitiesDirectory: join(workspace, 'capabilities'),
        }),
    });

    try {
      for (const name of [
        'cli.ts',
        'tsconfig.json',
        'package.json',
        'AGENT.md',
        'config',
      ])
        await symlink(join(starterRoot, name), join(workspace, name));
      await symlink(installed, join(workspace, 'node_modules'));
      await Bun.write(
        join(workspace, 'agent.json'),
        await Bun.file(join(starterRoot, 'agent.example.json')).text()
      );
      const capFile = join(workspace, 'capabilities', 'ping', 'index.ts');
      const writeCap = async (tag: string) => {
        await Bun.write(
          capFile,
          [
            "import { module } from '@macro-inc/muppet/core/capability';",
            "import type { Context } from '@macro-inc/teammate/behavior/index.ts';",
            `export const ping = async (_context: Context) => ${JSON.stringify(tag)};`,
            "export const capability = module({ name: 'ping', summary: 'Ping.', file: import.meta.path, functions: { ping } });",
          ].join('\n')
        );
      };
      await writeCap('v1');

      const scriptType = Bun.resolveSync(
        '@macro-inc/teammate/behavior/index.ts',
        workspace
      );
      const makeSource = (tag: string) =>
        [
          `import type { Script } from ${JSON.stringify(scriptType)};`,
          `import { ping } from ${JSON.stringify(capFile)};`,
          'export async function main({ context, log }: Script) {',
          `  log(${JSON.stringify(tag)});`,
          '  return {',
          '    wake: context.mcp.wake,',
          '    envWake: process.env.MUPPET_WAKE_ID,',
          '    principal: await (await context.macro()).myPrincipalId(),',
          '    leaked: JSON.stringify(process.env).includes("mak_secret"),',
          `    nonceLeaked: process.env[${JSON.stringify(workerNonceVariable)}] !== undefined,`,
          '    cap: await ping(context),',
          '  };',
          '}',
        ].join('\n');

      const src1 = makeSource('one');
      const run1 = await runner.run(src1, {
        timeoutMs: 30_000,
        checked: sourceHash(src1),
        wakeId: 'wake-alpha',
        invocationId: 'inv-1',
      });
      expect(run1.warm).toBe(false);
      expect(run1.executed).toEqual({
        kind: 'succeeded',
        output: {
          wake: 'wake-alpha',
          envWake: 'wake-alpha',
          principal: 'macro|worker-test',
          leaked: false,
          nonceLeaked: false,
          cap: 'v1',
        },
        logs: 'one',
      });

      // Second run reuses the warm worker and sees its own wakeId.
      const src2 = makeSource('two');
      const run2 = await runner.run(src2, {
        timeoutMs: 10_000,
        checked: sourceHash(src2),
        wakeId: 'wake-beta',
        invocationId: 'inv-2',
      });
      expect(run2.warm).toBe(true);
      expect(run2.executed).toEqual({
        kind: 'succeeded',
        output: {
          wake: 'wake-beta',
          envWake: 'wake-beta',
          principal: 'macro|worker-test',
          leaked: false,
          nonceLeaked: false,
          cap: 'v1',
        },
        logs: 'two',
      });

      // Editing a capability invalidates the idle worker so the next run picks up v2.
      await writeCap('v2');
      const future = new Date(Date.now() + 2_000);
      await utimes(capFile, future, future);
      const src3 = makeSource('three');
      const run3 = await runner.run(src3, {
        timeoutMs: 30_000,
        checked: sourceHash(src3),
        wakeId: 'wake-gamma',
        invocationId: 'inv-3',
      });
      expect(run3.warm).toBe(false);
      expect(run3.executed).toEqual({
        kind: 'succeeded',
        output: {
          wake: 'wake-gamma',
          envWake: 'wake-gamma',
          principal: 'macro|worker-test',
          leaked: false,
          nonceLeaked: false,
          cap: 'v2',
        },
        logs: 'three',
      });
    } finally {
      await runner.close();
      relay.stop();
      macro.stop(true);
      await rm(workspace, { recursive: true, force: true });
    }
  }, 60_000);
});
