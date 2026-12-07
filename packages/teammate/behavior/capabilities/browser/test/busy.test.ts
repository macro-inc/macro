import { expect, test } from 'bun:test';
import { busyMarker, lingerMs, refreshEveryMs } from '../busy.ts';

test('a use marks its own file from its start, touches it while it runs, and lingers as its .linger file after it ends', async () => {
  const done: string[] = [];
  const refreshes: (() => void)[] = [];
  const lingers: {
    readonly milliseconds: number;
    readonly run: () => Promise<void>;
  }[] = [];
  let stopped = 0;
  const busy = busyMarker({
    directory: '/run/macro-agent/browser-busy',
    join: (...parts) => parts.join('/'),
    files: {
      mark: async (path) => {
        done.push(`mark ${path}`);
      },
      clear: async (path) => {
        done.push(`clear ${path}`);
      },
    },
    timers: {
      every: (milliseconds, run) => {
        expect(milliseconds).toBe(refreshEveryMs);
        refreshes.push(run);
        return () => {
          stopped++;
        };
      },
      after: (milliseconds, run) => {
        lingers.push({ milliseconds, run });
      },
    },
    name: () => 'use-1',
    failed: (error) => {
      throw error;
    },
  });

  const answer = await busy.hold(async () => {
    done.push('use');
    refreshes[0]?.();
    await Promise.resolve();
    return 'seen';
  });

  expect(answer).toBe('seen');
  expect(stopped).toBe(1);
  expect(lingers.map((linger) => linger.milliseconds)).toEqual([lingerMs]);
  await lingers[0]?.run();
  expect(done).toEqual([
    'mark /run/macro-agent/browser-busy/use-1',
    'use',
    'mark /run/macro-agent/browser-busy/use-1',
    'mark /run/macro-agent/browser-busy/use-1.linger',
    'clear /run/macro-agent/browser-busy/use-1',
    'clear /run/macro-agent/browser-busy/use-1.linger',
  ]);
});

test('uses that overlap keep files of their own, and one that fails still lets its file go', async () => {
  const files = new Set<string>();
  const lingers: (() => Promise<void>)[] = [];
  let next = 0;
  const busy = busyMarker({
    directory: '/busy',
    join: (...parts) => parts.join('/'),
    files: {
      mark: async (path) => {
        files.add(path);
      },
      clear: async (path) => {
        files.delete(path);
      },
    },
    timers: {
      every: () => () => undefined,
      after: (_, run) => {
        lingers.push(run);
      },
    },
    name: () => `use-${++next}`,
    failed: (error) => {
      throw error;
    },
  });

  let finishStep: (value: string) => void = () => undefined;
  const step = busy.hold(
    () =>
      new Promise<string>((resolve) => {
        finishStep = resolve;
      })
  );
  await expect(
    busy.hold(async () => {
      expect([...files]).toEqual(['/busy/use-1', '/busy/use-2']);
      throw new Error('the page closed');
    })
  ).rejects.toThrow('the page closed');
  // The failed use lingers, beside the step still in flight.
  expect([...files]).toEqual(['/busy/use-1', '/busy/use-2.linger']);
  await lingers[0]?.();
  // The step that is still running keeps the browser busy.
  expect([...files]).toEqual(['/busy/use-1']);

  finishStep('done');
  expect(await step).toBe('done');
  await lingers[1]?.();
  expect([...files]).toEqual([]);
});

test("a marker that can't be written never stops the use, and is reported", async () => {
  const reported: string[] = [];
  const lingers: (() => Promise<void>)[] = [];
  const busy = busyMarker({
    directory: '/busy',
    join: (...parts) => parts.join('/'),
    files: {
      mark: async () => {
        throw new Error('read-only file system');
      },
      clear: async () => {
        throw new Error('read-only file system');
      },
    },
    timers: {
      every: () => () => undefined,
      after: (_, run) => {
        lingers.push(run);
      },
    },
    name: () => 'use-1',
    failed: (error) => {
      reported.push(error instanceof Error ? error.message : String(error));
    },
  });

  expect(await busy.hold(async () => 'seen')).toBe('seen');
  await lingers[0]?.();
  // Its start, its linger file, clearing its file, clearing the linger.
  expect(reported).toEqual([
    'read-only file system',
    'read-only file system',
    'read-only file system',
    'read-only file system',
  ]);
});
