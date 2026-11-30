import { expect, test } from 'bun:test';
import { module } from '@macro-inc/muppet/core/capability';
import { ownCapabilities } from '../own.ts';

const join = (...parts: readonly string[]) => parts.join('/');

test("the agent's own capabilities are every module its repository's capabilities export", async () => {
  const weather = module({
    name: 'weather',
    summary: 'Looks up the weather.',
    file: '/repo/capabilities/weather/index.ts',
    functions: { forecast: async () => 'sunny' },
  });
  const found = await ownCapabilities({
    root: '/repo',
    join,
    disk: {
      list: async () => ['README.md', 'weather'],
      exists: async (path) => path === '/repo/capabilities/weather/index.ts',
    },
    load: async (path) => ({
      capability: path.includes('weather') ? weather : undefined,
    }),
  });
  expect(found).toEqual([weather]);
});

test('one that exports no module stops the boot, naming it', async () => {
  const found = ownCapabilities({
    root: '/repo',
    join,
    disk: { list: async () => ['broken'], exists: async () => true },
    load: async () => ({ capability: { kind: 'module', name: 'broken' } }),
  });
  await expect(found).rejects.toThrow('/repo/capabilities/broken/index.ts');
});

test('a repository without any has none', async () => {
  expect(
    await ownCapabilities({
      root: '/repo',
      join,
      disk: { list: async () => [], exists: async () => false },
      load: async () => {
        throw new Error('nothing to load');
      },
    })
  ).toEqual([]);
});
