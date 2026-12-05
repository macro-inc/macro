/**
 * Every migration this package carries (`.migrations/<NN>/`), and the test
 * fixture, checked the way CI checks them: the manifest is valid and its
 * number is its folder's; each `test/<case>` turns `before/` into `after/`
 * byte for byte, touches only `touches`, and changes nothing when run again;
 * and on a freshly rendered starter template it changes nothing.
 */
import { describe, expect, test } from 'bun:test';
import { cp, mkdtemp, readdir, readFile, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { shell } from '../../../context/index.ts';
import { runnerFlags } from '../context.ts';
import { covered, folderOf, readManifest } from '../manifest.ts';

const packageRoot = join(import.meta.dir, '..', '..', '..', '..');
const catalogs = [
  join(packageRoot, '.migrations'),
  join(import.meta.dir, 'fixtures'),
];
const runner = join(import.meta.dir, '..', 'runner.ts');
const starter = join(packageRoot, '..', 'starter-agent');
/** What a new repository never gets from the starter's folder. */
const notTemplate = new Set(['node_modules', '.direnv', 'test']);

const folders = async (directory: string): Promise<readonly string[]> =>
  (await readdir(directory).catch((): string[] => []))
    .filter((name) => /^\d+$/.test(name))
    .sort();

/** Every file under `directory`, by its path relative to it, with its bytes. */
const files = async (directory: string): Promise<Map<string, Buffer>> => {
  const found = new Map<string, Buffer>();
  const names = await readdir(directory, { recursive: true });
  for (const name of names.sort()) {
    const path = join(directory, name);
    if ((await stat(path)).isFile()) found.set(name, await readFile(path));
  }
  return found;
};

/** The paths whose bytes differ between two trees. */
const differing = (
  before: Map<string, Buffer>,
  after: Map<string, Buffer>
): readonly string[] =>
  [...new Set([...before.keys(), ...after.keys()])]
    .filter((path) => {
      const one = before.get(path);
      const two = after.get(path);
      return one === undefined || two === undefined || !one.equals(two);
    })
    .sort();

const run = async (main: string, repository: string): Promise<boolean> => {
  const ran = await shell.run(
    [process.execPath, ...runnerFlags, runner, main, repository],
    {
      cwd: repository,
      timeoutMs: 60_000,
    }
  );
  if (ran.code !== 0) throw new Error(`apply failed: ${ran.stderr.trim()}`);
  const result: unknown = JSON.parse(
    ran.stdout.trim().split('\n').at(-1) ?? ''
  );
  if (
    typeof result !== 'object' ||
    result === null ||
    !('changed' in result) ||
    typeof result.changed !== 'boolean'
  )
    throw new Error(`apply printed ${ran.stdout}`);
  return result.changed;
};

const scratch = () => mkdtemp(join(tmpdir(), 'teammate-migration-'));

/** The starter template as a new repository has it: its files, with `agent.json` from the example. */
const renderedTemplate = async (): Promise<string> => {
  const directory = await scratch();
  await cp(starter, directory, {
    recursive: true,
    filter: (source) =>
      !relative(starter, source)
        .split('/')
        .some((part) => notTemplate.has(part) || part.startsWith('.scripts')),
  });
  await cp(
    join(directory, 'agent.example.json'),
    join(directory, 'agent.json')
  );
  await rm(join(directory, 'agent.example.json'));
  return directory;
};

test('the fixture catalog has a migration, so the walk below checks something', async () => {
  expect(await folders(join(import.meta.dir, 'fixtures'))).toEqual(['01']);
});

for (const catalog of catalogs)
  for (const folder of await folders(catalog))
    describe(`${relative(packageRoot, catalog)}/${folder}`, () => {
      const directory = join(catalog, folder);
      const main = join(directory, 'main.ts');

      test('its manifest is valid, has an owner message and no state, and is numbered as its folder', async () => {
        const read = readManifest(
          await readFile(join(directory, 'MIGRATION.md'), 'utf8')
        );
        if (read.kind !== 'valid') throw new Error(read.error);
        expect(folderOf(read.manifest.number)).toBe(folder);
        expect(read.manifest.status).toBeNull();
        expect(read.manifest.ownerMessage.trim()).not.toBe('');
        // A source carries no answer: those are written only into a brain.
        expect(
          read.document.entries
            .map(({ key }) => key)
            .filter((key) =>
              [
                'status',
                'decided_at',
                'decided_by',
                'reason',
                'commit',
              ].includes(key)
            )
        ).toEqual([]);
        expect((await stat(main)).isFile()).toBe(true);
      });

      test('each case turns before into after, inside touches, and once', async () => {
        const read = readManifest(
          await readFile(join(directory, 'MIGRATION.md'), 'utf8')
        );
        if (read.kind !== 'valid') throw new Error(read.error);
        const cases = await readdir(join(directory, 'test')).catch(
          (): string[] => []
        );
        expect(cases.length).toBeGreaterThan(0);
        for (const name of cases.sort()) {
          const repository = await scratch();
          try {
            const before = join(directory, 'test', name, 'before');
            await cp(before, repository, { recursive: true });
            const original = await files(repository);
            const expected = await files(
              join(directory, 'test', name, 'after')
            );
            const changed = await run(main, repository);
            const applied = await files(repository);
            expect({ name, differing: differing(applied, expected) }).toEqual({
              name,
              differing: [],
            });
            const diff = differing(original, applied);
            expect(changed).toBe(diff.length > 0);
            expect(
              diff.filter((path) => !covered(read.manifest.touches, path))
            ).toEqual([]);
            expect(await run(main, repository)).toBe(false);
            expect(differing(applied, await files(repository))).toEqual([]);
          } finally {
            await rm(repository, { recursive: true, force: true });
          }
        }
      });

      test('a freshly rendered template is already in its shape', async () => {
        const repository = await renderedTemplate();
        try {
          const before = await files(repository);
          expect(await run(main, repository)).toBe(false);
          expect(differing(before, await files(repository))).toEqual([]);
        } finally {
          await rm(repository, { recursive: true, force: true });
        }
      });
    });
