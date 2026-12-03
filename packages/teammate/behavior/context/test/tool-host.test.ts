import { afterEach, beforeEach, expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startToolHost } from '../tool-host/index.ts';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'tool-host-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

/** Whether a process is still running: a zombie, killed and waiting to be reaped, is not. */
const alive = (pid: number): boolean => {
  try {
    const stat = readFileSync(`/proc/${pid}/stat`, 'utf8');
    return !/^\d+ \(.*\) Z/.test(stat);
  } catch {
    return false;
  }
};

test('a command runs with only the environment the host was given, and streams its output', async () => {
  const host = startToolHost({
    sandbox: [],
    environment: { PATH: process.env.PATH ?? '', ONLY: 'this' },
  });
  try {
    const chunks: Buffer[] = [];
    const { exitCode } = await host.bash.exec(
      'echo "$ONLY $(printenv HOME || echo no home)"; exit 3',
      root,
      { onData: (data) => chunks.push(data) }
    );
    expect(exitCode).toBe(3);
    expect(Buffer.concat(chunks).toString()).toBe('this no home\n');
  } finally {
    await host.close();
  }
});

test('files are read, written and checked through the host', async () => {
  const host = startToolHost({ sandbox: [], environment: {} });
  try {
    const file = join(root, 'deep', 'note.md');
    await host.write.mkdir(join(root, 'deep'));
    await host.write.writeFile(file, 'hello');
    expect((await host.read.readFile(file)).toString()).toBe('hello');
    await host.edit.access(file);
    await expect(host.read.access(join(root, 'missing'))).rejects.toThrow(
      'ENOENT'
    );
  } finally {
    await host.close();
  }
});

test('an aborted command is killed with everything it started', async () => {
  const host = startToolHost({
    sandbox: [],
    environment: { PATH: process.env.PATH ?? '' },
  });
  try {
    const abort = new AbortController();
    const pids = Promise.withResolvers<number[]>();
    const ran = host.bash.exec('sleep 30 & echo "$$ $!"; wait', root, {
      signal: abort.signal,
      onData: (data) =>
        pids.resolve(data.toString().trim().split(' ').map(Number)),
    });
    const started = await pids.promise;
    expect(started.every(alive)).toBe(true);
    abort.abort();
    await expect(ran).rejects.toThrow('aborted');
    // A kill is delivered at once but takes effect when the kernel gets to
    // it: give the processes a moment to die.
    const deadline = Date.now() + 2_000;
    while (started.some(alive) && Date.now() < deadline)
      await Bun.sleep(20);
    expect(started.some(alive)).toBe(false);
  } finally {
    await host.close();
  }
});

test('closing the host ends the commands still running', async () => {
  const host = startToolHost({
    sandbox: [],
    environment: { PATH: process.env.PATH ?? '' },
  });
  const pid = Promise.withResolvers<number>();
  const ran = host.bash.exec('echo $$; sleep 30', root, {
    onData: (data) => pid.resolve(Number(data.toString())),
  });
  const started = await pid.promise;
  await host.close();
  await ran.catch(() => undefined);
  expect(alive(started)).toBe(false);
  await expect(
    host.bash.exec('true', root, { onData: () => undefined })
  ).rejects.toThrow('the tool host exited');
});

test('a command past its timeout is killed and reported as a timeout, as Pi reads one', async () => {
  const host = startToolHost({
    sandbox: [],
    environment: { PATH: process.env.PATH ?? '' },
  });
  try {
    await expect(
      host.bash.exec('sleep 30', root, {
        onData: () => undefined,
        timeout: 0.2,
      })
    ).rejects.toThrow('timeout:0.2');
    for (const timeout of [0, -1, Number.NaN])
      await expect(
        host.bash.exec('true', root, { onData: () => undefined, timeout })
      ).rejects.toThrow('Invalid timeout');
  } finally {
    await host.close();
  }
});

test('a command that leaves a child in the background holding its output still ends when its shell does', async () => {
  const host = startToolHost({
    sandbox: [],
    environment: { PATH: process.env.PATH ?? '' },
  });
  try {
    const chunks: Buffer[] = [];
    const { exitCode } = await host.bash.exec(
      'echo started; sleep 30 &',
      root,
      {
        onData: (data) => chunks.push(data),
      }
    );
    expect(exitCode).toBe(0);
    expect(Buffer.concat(chunks).toString()).toBe('started\n');
  } finally {
    await host.close();
  }
});
