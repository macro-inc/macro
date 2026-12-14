// The X clipboard: served by a child that holds the value, never in its arguments, for up to 20 seconds (or until replaced).
import { expect, test } from 'bun:test';
import type { RunOptions, Started } from '../../../context/shell.ts';
import { fixedClock } from '../../../context/test/fakes.ts';
import { serveScript, xClipboard } from '../clipboard.ts';

type Spawned = {
  readonly argv: readonly string[];
  readonly options: RunOptions & { readonly detached?: boolean };
};

const fake = (
  exit?: number,
  read = { code: 0, stdout: 'from-a-page' },
  ready = async () => {}
) => {
  const started: Spawned[] = [];
  const ran: Spawned[] = [];
  const shell = {
    start: (argv: readonly string[], options = {}): Started => {
      started.push({ argv, options });
      return {
        pid: 1,
        exited:
          exit === undefined
            ? new Promise<number>(() => {})
            : Promise.resolve(exit),
        kill: () => undefined,
      };
    },
    run: async (argv: readonly string[], options: RunOptions = {}) => {
      ran.push({ argv, options });
      return { ...read, stderr: '' };
    },
    alive: () => true,
  };
  const clipboard = xClipboard({
    shell,
    clock: fixedClock('2026-11-11T12:00:00Z'),
    ready,
  });
  return { started, ran, clipboard };
};

test('a copy is served from stdin by a detached xclip that lasts 20 seconds without -loops, marked for the harness meanwhile', async () => {
  const { started, clipboard } = fake();
  await clipboard.put('the-value-0123456789');
  expect(started).toEqual([
    {
      argv: [
        'sh',
        '-c',
        serveScript,
        'sh',
        'state/shared/clipboard-secrets',
        '20',
        // When the mark's time is up: the 20 s limit and a 10 s margin.
        '1794398430',
      ],
      options: { stdin: 'the-value-0123456789', detached: true },
    },
  ]);
  expect(serveScript).not.toContain('-loops');
  expect(JSON.stringify(started[0]?.argv)).not.toContain('the-value');
});

test("a server that dies at once is a failure that doesn't name the value", async () => {
  const { clipboard } = fake(127);
  const error = await clipboard.put('the-value-0123456789').then(
    () => 'no error',
    (thrown: unknown) =>
      thrown instanceof Error ? thrown.message : String(thrown)
  );
  expect(error).toBe(
    "couldn't put it on the clipboard: xclip exited 127 (is xclip installed, and DISPLAY set?)"
  );
});

test('reading takes the clipboard as it is, and an empty one is refused', async () => {
  expect(await fake().clipboard.take()).toBe('from-a-page');
  const { ran } = fake();
  expect(ran).toEqual([]);
  const empty = fake(undefined, { code: 1, stdout: '' });
  await expect(empty.clipboard.take()).rejects.toThrow(
    'the clipboard is empty'
  );
  expect(empty.ran[0]?.argv).toEqual([
    'xclip',
    '-selection',
    'clipboard',
    '-o',
  ]);
});

test('a shorter hold is passed to timeout, to the millisecond, and never past 20 seconds', async () => {
  const { started, clipboard } = fake();
  await clipboard.put('code', 8_000);
  await clipboard.put('code', 4_321.9);
  await clipboard.put('code', 60_000);
  expect(started.map(({ argv }) => argv[5])).toEqual(['8', '4.321', '20']);
  // The mark lasts the whole limit and a margin whatever the hold; each put
  // waits 150 ms to see its server start, so they are made at 12:00:00, .15
  // and .3.
  expect(started.map(({ argv }) => argv[6])).toEqual([
    '1794398430',
    '1794398431',
    '1794398431',
  ]);
  // Never `timeout 0`, which is no limit at all.
  await clipboard.put('code', 0.4);
  expect(started.at(-1)?.argv[5]).toBe('0.001');
});

test('the server marks the clipboard with when its time is up while xclip serves it, under $HOME, and removes the mark after', async () => {
  const { mkdtempSync, mkdirSync, writeFileSync, chmodSync, readdirSync } =
    await import('node:fs');
  const { join } = await import('node:path');
  const { tmpdir } = await import('node:os');
  const home = mkdtempSync(join(tmpdir(), 'clipboard-home-'));
  const bin = join(home, 'bin');
  mkdirSync(bin);
  const marks = 'state/shared/clipboard-secrets';
  // Stands in for `timeout … xclip`: copies the marks while it serves.
  writeFileSync(
    join(bin, 'timeout'),
    `#!/bin/sh\ncat "$HOME/${marks}"/* > "$HOME/seen"\ncat > /dev/null\nexit 3\n`
  );
  chmodSync(join(bin, 'timeout'), 0o755);
  // Already past, so the shell doesn't wait it out.
  const ends = String(Math.floor(Date.now() / 1000) - 1);
  const served = Bun.spawnSync(
    ['sh', '-c', serveScript, 'sh', marks, '20', ends],
    {
      env: { HOME: home, PATH: `${bin}:${process.env.PATH ?? ''}` },
      stdin: new TextEncoder().encode('the-value'),
    }
  );
  expect(served.exitCode).toBe(3);
  expect((await Bun.file(join(home, 'seen')).text()).trim()).toBe(ends);
  expect(readdirSync(join(home, marks))).toEqual([]);
});

test.skipIf(Bun.which('xclip') === null || (process.env.DISPLAY ?? '') === '')(
  'real xclip serves multiple reads until timeout expires, rather than exiting after the first request',
  async () => {
    const { mkdtempSync, rmSync } = await import('node:fs');
    const { join } = await import('node:path');
    const { tmpdir } = await import('node:os');
    const home = mkdtempSync(join(tmpdir(), 'clipboard-xclip-'));
    try {
      const ends = String(Math.floor(Date.now() / 1000) + 2);
      const server = Bun.spawn(
        [
          'sh',
          '-c',
          serveScript,
          'sh',
          'state/shared/clipboard-secrets',
          '1.5',
          ends,
        ],
        {
          env: { ...process.env, HOME: home },
          stdin: new TextEncoder().encode('multi-read-secret'),
        }
      );
      await Bun.sleep(150);
      const first = Bun.spawnSync(['xclip', '-selection', 'clipboard', '-o']);
      const second = Bun.spawnSync(['xclip', '-selection', 'clipboard', '-o']);
      expect(first.exitCode).toBe(0);
      expect(second.exitCode).toBe(0);
      expect(first.stdout.toString()).toBe('multi-read-secret');
      expect(second.stdout.toString()).toBe('multi-read-secret');
      server.kill();
      await server.exited;
    } finally {
      rmSync(home, { recursive: true, force: true });
    }
  }
);

test('xclip waits for the display to be ready', async () => {
  const gate: { release: () => void } = { release: () => {} };
  const ready = () =>
    new Promise<void>((resolve) => {
      gate.release = resolve;
    });
  const { started, ran, clipboard } = fake(undefined, undefined, ready);
  const putting = clipboard.put('code');
  await Promise.resolve();
  expect(started).toEqual([]);
  gate.release();
  await putting;
  expect(started).toHaveLength(1);

  const taking = clipboard.take();
  await Promise.resolve();
  expect(ran).toEqual([]);
  gate.release();
  expect(await taking).toBe('from-a-page');
  expect(ran).toHaveLength(1);
});
