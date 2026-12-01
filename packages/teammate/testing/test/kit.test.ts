import { expect, test } from 'bun:test';
import {
  day,
  fakeContext,
  fakeShell,
  fixedClock,
  memoryDisk,
  ran,
} from '../index.ts';

test('a file is modified when the clock said, so age can be tested by moving it', async () => {
  const clock = fixedClock('2026-12-01T00:00:00Z');
  const disk = memoryDisk({}, clock);
  await disk.write('/a', 'x');
  clock.advance(day);
  await disk.write('/b', 'y');
  expect((await disk.modified('/a'))?.toString()).toBe('2026-12-01T00:00:00Z');
  expect((await disk.modified('/b'))?.toString()).toBe('2026-12-02T00:00:00Z');
  expect(await disk.modified('/missing')).toBeUndefined();
});

test('create refuses a file that is there, remove takes a directory, list names what is in it', async () => {
  const disk = memoryDisk({ '/d/one': '1', '/d/sub/two': '2' });
  expect(await disk.create('/d/one', 'again')).toBe(false);
  expect(await disk.create('/d/three', '3')).toBe(true);
  expect(await disk.list('/d')).toEqual(['one', 'sub', 'three'].sort());
  await disk.remove('/d/sub');
  expect(await disk.list('/d')).toEqual(['one', 'three']);
});

test('the shell runs nothing and says what it was asked', async () => {
  const shell = fakeShell((argv) =>
    argv[0] === 'git' ? ran(0, 'main\n') : undefined
  );
  expect((await shell.run(['git', 'branch'])).stdout).toBe('main\n');
  expect((await shell.run(['ls'])).code).toBe(0);
  expect(shell.commands).toEqual([['git', 'branch'], ['ls']]);
});

test('a fake context has paths, a moving clock and no Macro until a test gives one', async () => {
  const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
  expect(context.state.memory('shared')).toBe('/agent/state/memory/shared');
  context.clock.advance(day);
  expect(context.clock.now().toString()).toBe('2026-12-02T10:00:00Z');
  await context.log.event('wakes', { n: 1 });
  expect(context.disk.files.get('/agent/state/log/wakes.jsonl')).toContain(
    '"n":1'
  );
  await expect(context.macro()).rejects.toThrow(
    "didn't expect the context's Macro"
  );
  const own = fakeContext({ environment: async () => ({ A: '1' }) });
  expect(await own.environment()).toEqual({ A: '1' });
});
