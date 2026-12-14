import { afterEach, expect, test } from 'bun:test';
import { join } from 'node:path';
import { buildOverlay } from '../../../../patches.ts';
import { disk, shell } from '../../../context/index.ts';
import { output } from '../../../context/shell.ts';
import { type Sandbox, sandbox } from '../../heartbeat/test/sandbox.ts';
import {
  listPatches,
  type Ports,
  patchLibrary,
  recordPatch,
  removePatch,
} from '../library.ts';
import { type BootPatches, PatchRecords, patchFile } from '../records.ts';

const made: Sandbox[] = [];
afterEach(async () => {
  for (const box of made.splice(0)) await box.remove();
});

const libBefore = "export const value = 'original';\n";
const libAfter = "export const value = 'patched';\n";

/** The agent's repository (a sandbox with a remote) and an image with two packages. */
const setup = async () => {
  const box = await sandbox();
  made.push(box);
  const modules = join(box.root, 'image', 'node_modules');
  const lib = join(modules, 'lib');
  await box.write(
    join(lib, 'package.json'),
    JSON.stringify({ name: 'lib', version: '1.0.0', type: 'module' })
  );
  await box.write(join(lib, 'index.js'), libBefore);
  const teammate = join(modules, '@macro-inc', 'teammate');
  await box.write(
    join(teammate, 'package.json'),
    JSON.stringify({ name: '@macro-inc/teammate', version: '2.0.0' })
  );
  await box.write(
    join(teammate, 'behavior', 'agent', 'guard.ts'),
    'export const allow = false;\n'
  );
  const booted: { current: BootPatches | undefined } = {
    current: {
      at: '2026-12-02T12:00:00Z',
      mode: 'on',
      modules,
      patches: [],
    },
  };
  let tick = 0;
  const ports: Ports = {
    root: box.live,
    worktrees: '.worktrees',
    join,
    disk,
    shell,
    identity: { name: 't', email: 't@t' },
    // Each call a second later, so branches are named apart.
    now: () =>
      Temporal.Instant.from('2026-12-02T12:00:00Z').add({ seconds: tick++ }),
    repository: box.repository(),
    patchesDirectory: join(box.live, 'patches'),
    records: async () => {
      const text = await disk.read(join(box.live, 'patches', 'patches.json'));
      return text === undefined
        ? []
        : PatchRecords.parse(JSON.parse(text)).patches;
    },
    booted: async () => booted.current,
  };
  return { box, modules, ports, booted };
};

/** What `land` does with a patch branch, here without the check: main fast-forwards to it. */
const landed = async (box: Sandbox, branch: string): Promise<void> => {
  await box.git(box.live, 'merge', '-q', '--ff-only', branch);
};

test('a patch is written in a prepared copy, recorded on a branch, and laid over the package once landed', async () => {
  const { box, modules, ports } = await setup();
  const { directory, version } = await patchLibrary(ports, {
    package: 'lib',
    why: 'fix the value',
    source: 'task-1',
  });
  expect(version).toBe('1.0.0');
  expect(directory).toBe(join(box.live, '.worktrees', 'patch-lib', 'package'));
  expect(await disk.read(join(directory, 'index.js'))).toBe(libBefore);
  await disk.write(join(directory, 'index.js'), libAfter);

  const { branch, file } = await recordPatch(ports, { package: 'lib' });
  expect(branch).toStartWith('patch/lib-');
  expect(file).toBe(`patches/${patchFile('lib', '1.0.0')}`);
  expect(await box.subjects(box.live, branch)).toStartWith(
    'fix(patches): patch lib 1.0.0: fix the value\n'
  );
  expect(
    PatchRecords.parse(
      JSON.parse(
        await box.git(box.live, 'show', `${branch}:patches/patches.json`)
      )
    ).patches
  ).toEqual([
    {
      package: 'lib',
      version: '1.0.0',
      why: 'fix the value',
      source: 'task-1',
      created: expect.any(String),
    },
  ]);
  // The live checkout is untouched until it lands; the prepared copy is gone.
  expect(await box.exists(join(box.live, 'patches'))).toBe(false);
  expect(await box.exists(join(box.live, '.worktrees', 'patch-lib'))).toBe(
    false
  );
  expect(await box.git(box.live, 'worktree', 'list')).not.toContain('branch-');

  await landed(box, branch);
  const booted = await buildOverlay({
    workspace: box.live,
    modules,
    off: false,
    now: () => Temporal.Instant.from('2026-12-02T12:00:00Z'),
  });
  expect(booted.patches[0]?.status).toBe('applied');
  expect(
    await disk.read(join(box.live, 'node_modules', 'lib', 'index.js'))
  ).toBe(libAfter);
  expect(await listPatches({ ...ports, booted: async () => booted })).toEqual([
    expect.objectContaining({
      package: 'lib',
      status: 'applied',
      installed: '1.0.0',
    }),
  ]);
});

test('a second patch to a package starts from the first, and one can be removed', async () => {
  const { box, ports } = await setup();
  const first = await patchLibrary(ports, { package: 'lib', why: 'one' });
  await disk.write(join(first.directory, 'index.js'), libAfter);
  await landed(box, (await recordPatch(ports, { package: 'lib' })).branch);

  const second = await patchLibrary(ports, { package: 'lib', why: 'two' });
  expect(await disk.read(join(second.directory, 'index.js'))).toBe(libAfter);
  await disk.write(join(second.directory, 'extra.js'), 'export {};\n');
  await landed(box, (await recordPatch(ports, { package: 'lib' })).branch);
  const patch = await disk.read(
    join(box.live, 'patches', patchFile('lib', '1.0.0'))
  );
  expect(patch).toContain('+++ b/index.js');
  expect(patch).toContain('+++ b/extra.js');
  expect((await ports.records()).map(({ why }) => why)).toEqual(['two']);

  const { branch } = await removePatch(ports, { package: 'lib' });
  expect(await box.subjects(box.live, branch)).toStartWith(
    'chore(patches): remove the patch to lib 1.0.0\n'
  );
  await landed(box, branch);
  expect(await ports.records()).toEqual([]);
  expect(
    await box.exists(join(box.live, 'patches', patchFile('lib', '1.0.0')))
  ).toBe(false);
});

test('a patch to any source file in @macro-inc/teammate is recorded cleanly', async () => {
  const { box, ports } = await setup();
  const { directory } = await patchLibrary(ports, {
    package: '@macro-inc/teammate',
    why: 'update guard behavior',
  });
  await disk.write(
    join(directory, 'behavior', 'agent', 'guard.ts'),
    'export const allow = true;\n'
  );
  const { branch, file } = await recordPatch(ports, {
    package: '@macro-inc/teammate',
  });
  expect(branch).toStartWith('patch/macro-inc+teammate-');
  expect(file).toBe(`patches/${patchFile('@macro-inc/teammate', '2.0.0')}`);
  await landed(box, branch);
  expect(await disk.read(join(box.live, file))).toContain(
    '+++ b/behavior/agent/guard.ts'
  );
});

test('a patch to a non-source file is refused before anything is recorded', async () => {
  const { box, ports } = await setup();
  const { directory } = await patchLibrary(ports, {
    package: 'lib',
    why: 'add native addon',
  });
  await disk.write(join(directory, 'build', 'addon.node'), 'not-source\n');
  expect(recordPatch(ports, { package: 'lib' })).rejects.toThrow(
    "the patch is refused: changes build/addon.node, which isn't TS or JS source"
  );
  expect((await box.git(box.live, 'branch', '--list', 'patch/*')).trim()).toBe(
    ''
  );
});

test('what patchLibrary and recordPatch refuse to start', async () => {
  const { ports, booted } = await setup();
  expect(recordPatch(ports, { package: 'lib' })).rejects.toThrow(
    "lib isn't prepared"
  );
  expect(patchLibrary(ports, { package: 'gone', why: 'x' })).rejects.toThrow(
    "gone isn't installed"
  );
  const { directory } = await patchLibrary(ports, { package: 'lib', why: 'x' });
  expect(patchLibrary(ports, { package: 'lib', why: 'x' })).rejects.toThrow(
    'already prepared'
  );
  expect(recordPatch(ports, { package: 'lib' })).rejects.toThrow(
    `nothing changed in ${directory}`
  );
  expect(removePatch(ports, { package: 'lib' })).rejects.toThrow(
    'you have no patch to lib'
  );
  booted.current = undefined;
  await output(shell, ['rm', '-rf', join(directory, '..')]);
  expect(patchLibrary(ports, { package: 'lib', why: 'x' })).rejects.toThrow(
    'no patches on this boot'
  );
});

test('a patch that no longer fits is prepared unpatched and said so, so it can be written again', async () => {
  const { box, modules, ports } = await setup();
  const first = await patchLibrary(ports, { package: 'lib', why: 'one' });
  await disk.write(join(first.directory, 'index.js'), libAfter);
  await landed(box, (await recordPatch(ports, { package: 'lib' })).branch);
  // The image moves on: the same line now says something else.
  await disk.write(
    join(modules, 'lib', 'index.js'),
    "export const value = 'moved';\n"
  );
  const again = await patchLibrary(ports, { package: 'lib', why: 'again' });
  expect(again.existing).toBe('not-applied');
  expect(await disk.read(join(again.directory, 'index.js'))).toBe(
    "export const value = 'moved';\n"
  );
  await disk.write(join(again.directory, 'index.js'), libAfter);
  expect((await recordPatch(ports, { package: 'lib' })).branch).toStartWith(
    'patch/lib-'
  );
});

test('names are checked first, scoped and dashed names never share a copy, and a failed branch is gone', async () => {
  const { box, modules, ports } = await setup();
  expect(
    patchLibrary(ports, { package: '../escape', why: 'x' })
  ).rejects.toThrow();
  expect(recordPatch(ports, { package: '../../etc' })).rejects.toThrow();
  for (const name of ['@a/b', 'a-b']) {
    await box.write(
      join(modules, name, 'package.json'),
      JSON.stringify({ name, version: '1.0.0' })
    );
    await box.write(join(modules, name, 'index.js'), 'export {};\n');
  }
  const scoped = await patchLibrary(ports, { package: '@a/b', why: 'x' });
  const dashed = await patchLibrary(ports, { package: 'a-b', why: 'x' });
  expect(scoped.directory).not.toBe(dashed.directory);

  // A commit that can't be made (no identity) leaves no branch behind.
  await disk.write(join(scoped.directory, 'index.js'), 'export const x = 1;\n');
  box.env.GIT_AUTHOR_NAME = '';
  box.env.GIT_COMMITTER_NAME = '';
  expect(recordPatch(ports, { package: '@a/b' })).rejects.toThrow(
    "can't commit"
  );
  expect((await box.git(box.live, 'branch', '--list', 'patch/*')).trim()).toBe(
    ''
  );
});
