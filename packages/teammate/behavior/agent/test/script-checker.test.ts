import { afterAll, describe, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { scriptChecker } from '../script-checker.ts';

const config = join(import.meta.dir, '..', '..', '..', 'tsconfig.json');
const directory = await mkdtemp(join(import.meta.dir, '.checker-'));
afterAll(() => rm(directory, { recursive: true }));

describe('the script checker thread', () => {
  test('checks on its own thread, and quickly once warm', async () => {
    const deaths: Error[] = [];
    const thread = scriptChecker({
      config,
      died: (error) => void deaths.push(error),
    });
    // The first check reads TypeScript's libraries, on the thread: this
    // one keeps going meanwhile.
    let ticks = 0;
    const ticking = setInterval(() => {
      ticks += 1;
    }, 5);
    await thread.ready;
    const file = join(directory, 'a.ts');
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
    await thread.stop();
    expect(deaths.length).toBe(1);
    await expect(thread.check({ [file]: '' })).rejects.toThrow('exited');
  });

  test("says why it couldn't start", async () => {
    const thread = scriptChecker({
      config: join(directory, 'missing', 'tsconfig.json'),
      died: () => {},
    });
    await expect(thread.ready).rejects.toThrow();
    await thread.stop();
  });
});
