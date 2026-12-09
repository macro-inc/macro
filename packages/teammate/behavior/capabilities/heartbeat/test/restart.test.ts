import { expect, test } from 'bun:test';
import type { Ran } from '../../../context/shell.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import {
  answersHealth,
  markHealthy,
  restartExitCode,
  restarter,
} from '../restart.ts';

const restartFile = '/home/agent/.restart';
const listening = async () => undefined;
const never = () => new Promise<void>(() => undefined);
const lastGood = '/home/agent/state/last-good';
const sha = 'a'.repeat(40);
const deadlineMs = 180_000;
const checkMs = 15_000;

/** A clock that `sleep` moves on, so a wait of minutes takes none. */
const steppedTime = () => {
  let at = 0;
  return {
    now: () => at,
    sleep: async (milliseconds: number) => {
      at += milliseconds;
    },
  };
};

test('a restart touches the supervisor’s marker, then exits 75', async () => {
  const disk = memoryDisk();
  const seen: string[] = [];
  const restart = restarter({
    disk: {
      write: async (path, text) => {
        seen.push(`write ${path}`);
        await disk.write(path, text);
      },
    },
    file: restartFile,
    clock: fixedClock('2026-11-09T15:00:00Z'),
    exit: (code) => {
      seen.push(`exit ${code}`);
    },
  });
  await restart();
  expect(restartExitCode).toBe(75);
  expect(seen).toEqual([`write ${restartFile}`, 'exit 75']);
  expect(disk.files.get(restartFile)).toBe('2026-11-09T15:00:00Z\n');
});

test('a healthy boot writes the HEAD it booted from as the last good', async () => {
  const disk = memoryDisk();
  const asked: string[] = [];
  const git = async (args: readonly string[]): Promise<Ran> => {
    asked.push(args.join(' '));
    return { code: 0, stdout: `${sha}\n`, stderr: '' };
  };
  expect(
    await markHealthy({
      git,
      disk,
      file: lastGood,
      listening,
      macroAnswers: async () => true,
      ...steppedTime(),
    })
  ).toEqual({ sha, macroDownChecks: 0 });
  expect(asked).toEqual(['rev-parse --verify HEAD']);
  expect(disk.files.get(lastGood)).toBe(`${sha}\n`);
});

test('no HEAD to read: nothing is written, and it says why', async () => {
  const disk = memoryDisk();
  const git = async (): Promise<Ran> => ({
    code: 128,
    stdout: '',
    stderr: 'fatal: not a git repository',
  });
  await expect(
    markHealthy({
      git,
      disk,
      file: lastGood,
      listening,
      macroAnswers: async () => true,
      ...steppedTime(),
    })
  ).rejects.toThrow('not a git repository');
  expect(disk.files.has(lastGood)).toBe(false);
});

test('a boot that never hears while Macro answers is not healthy, so the launcher can roll it back', async () => {
  const disk = memoryDisk();
  const asked: string[] = [];
  const git = async (args: readonly string[]): Promise<Ran> => {
    asked.push(args.join(' '));
    return { code: 0, stdout: `${sha}\n`, stderr: '' };
  };
  const time = steppedTime();
  await expect(
    markHealthy({
      git,
      disk,
      file: lastGood,
      listening: never,
      macroAnswers: async () => true,
      deadlineMs,
      checkMs,
      ...time,
    })
  ).rejects.toThrow('not listening: Macro answers');
  expect(time.now()).toBe(deadlineMs);
  expect(asked).toEqual([]);
  expect(disk.files.has(lastGood)).toBe(false);
});

test('while Macro is down the boot waits instead of failing, and the deadline starts once Macro answers', async () => {
  const disk = memoryDisk();
  const git = async (): Promise<Ran> => ({
    code: 0,
    stdout: `${sha}\n`,
    stderr: '',
  });
  const time = steppedTime();
  // Down for an hour, far past the deadline; it hears a minute after Macro is back.
  const backAt = 60 * 60_000;
  const heardAt = backAt + 60_000;
  const heard = Promise.withResolvers<void>();
  const result = await markHealthy({
    git,
    disk,
    file: lastGood,
    listening: () => heard.promise,
    macroAnswers: async () => time.now() >= backAt,
    deadlineMs,
    checkMs,
    now: time.now,
    sleep: async (milliseconds) => {
      await time.sleep(milliseconds);
      if (time.now() >= heardAt) heard.resolve();
    },
  });
  expect(result).toEqual({ sha, macroDownChecks: backAt / checkMs - 1 });
  expect(disk.files.get(lastGood)).toBe(`${sha}\n`);
});

test('Macro answers when every host answers its health check below 500', async () => {
  const statuses: Record<string, number | 'refused'> = {};
  const answers = answersHealth(
    ['https://gateway.test/auth', 'https://gateway.test/connection-gateway'],
    async (url) => {
      const status = statuses[url] ?? 200;
      if (status === 'refused') throw new TypeError('fetch failed');
      return new Response(null, { status });
    }
  );
  expect(await answers()).toBe(true);
  statuses['https://gateway.test/auth/health'] = 401;
  expect(await answers()).toBe(true);
  statuses['https://gateway.test/connection-gateway/health'] = 503;
  expect(await answers()).toBe(false);
  statuses['https://gateway.test/connection-gateway/health'] = 'refused';
  expect(await answers()).toBe(false);
});
