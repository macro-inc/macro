import { afterAll, expect, test } from 'bun:test';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { disk } from '../index.ts';
import { ownCapabilities } from '../own.ts';

const root = await mkdtemp(join(tmpdir(), 'teammate-disk-'));
afterAll(() => rm(root, { recursive: true, force: true }));

test("a path through a file is missing, so the template's capabilities README is no capability", async () => {
  await mkdir(join(root, 'capabilities'), { recursive: true });
  await Bun.write(
    join(root, 'capabilities', 'README.md'),
    '# Your own capabilities\n'
  );
  expect(
    await disk.exists(join(root, 'capabilities', 'README.md', 'index.ts'))
  ).toBe(false);
  expect(
    await disk.read(join(root, 'capabilities', 'README.md', 'index.ts'))
  ).toBeUndefined();
  expect(
    await ownCapabilities({
      root,
      join,
      disk,
      load: async () => {
        throw new Error('nothing to load');
      },
    })
  ).toEqual([]);
});
