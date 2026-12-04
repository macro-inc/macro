import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import {
  chmod,
  lstat,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  realpath,
  rm,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { buildOverlay } from '../../../../patches.ts';
import { maxPatchBytes } from '../config.ts';
import { applyError, refusal, summary, triedStatus } from '../overlay.ts';
import { patchFile } from '../records.ts';

/**
 * Each test spawns git and Bun several times; on a machine at load 50-110
 * one of those has taken over a minute. This bounds a test by that work, not
 * by Bun's 5 s default; nothing in a test waits on time.
 */
const spawningMs = 120_000;

/**
 * Sets the owner's write bit on every directory and file under `path`, or
 * clears every write bit, in this process: no `chmod` child, so cleanup
 * never depends on spawning one under load. Links are left alone.
 */
const setWritable = async (path: string, writable: boolean): Promise<void> => {
  const stat = await lstat(path).catch(() => undefined);
  if (stat === undefined || stat.isSymbolicLink()) return;
  const mode = writable ? stat.mode | 0o200 : stat.mode & ~0o222;
  // A directory is opened before its entries are changed and closed after.
  if (stat.isDirectory()) {
    if (writable) await chmod(path, mode);
    for (const entry of await readdir(path))
      await setWritable(join(path, entry), writable);
    if (!writable) await chmod(path, mode);
    return;
  }
  await chmod(path, mode);
};

/** One directory per run of this file, so a test's copies never meet another run's. */
let temporaryRoot = '';
beforeAll(async () => {
  temporaryRoot = await mkdtemp(join(tmpdir(), 'patches-test-'));
}, spawningMs);

/**
 * Removes what a test made. A read-only image or overlay can't lose its
 * entries, so only when removing fails are its directories made writable
 * first; most trees go in one `rm`.
 */
const removeAll = async (directory: string): Promise<void> => {
  try {
    await rm(directory, { recursive: true, force: true });
  } catch {
    await setWritable(directory, true);
    await rm(directory, { recursive: true, force: true });
  }
};

const made: string[] = [];
// Cleanup is file work a loaded machine can slow too: bounded like a test.
afterEach(async () => {
  for (const directory of made.splice(0)) await removeAll(directory);
}, spawningMs);
afterAll(async () => {
  await removeAll(temporaryRoot);
}, spawningMs);

/** A diff of one file, as `bun patch` writes it. */
const diff = (path: string, before: string, after: string): string =>
  [
    `diff --git a/${path} b/${path}`,
    `--- a/${path}`,
    `+++ b/${path}`,
    '@@ -1 +1 @@',
    `-${before}`,
    `+${after}`,
    '',
  ].join('\n');

const write = async (path: string, text: string): Promise<void> => {
  await mkdir(join(path, '..'), { recursive: true });
  await writeFile(path, text);
};

const pkg = async (
  modules: string,
  name: string,
  version: string,
  files: Readonly<Record<string, string>>
): Promise<void> => {
  await write(
    join(modules, name, 'package.json'),
    JSON.stringify({ name, version, type: 'module', main: 'index.js' })
  );
  for (const [file, text] of Object.entries(files))
    await write(join(modules, name, file), text);
};

/**
 * Runs a command to its end in this process's thread: a synchronous spawn,
 * so the test never waits on an exit notice a loaded machine may lose.
 */
const run = async (
  argv: readonly string[],
  cwd: string,
  env: Readonly<Record<string, string>> = {}
): Promise<string> => {
  const ran = Bun.spawnSync([...argv], {
    cwd,
    env: { ...process.env, ...env },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  if (ran.exitCode !== 0)
    throw new Error(`${argv.join(' ')}: ${ran.stderr.toString()}`);
  return ran.stdout.toString();
};

const libBefore = "export const value = 'original';";
const libAfter = "export const value = 'patched';";

/**
 * The image's packages and a workspace (a git repository, like an agent's):
 * `lib` (the one patched), `user` (imports `lib` and `single`), `single`
 * (counts how often it loads), `@scope/thing`.
 */
const setup = async ({ libVersion = '1.0.0', lib = libBefore } = {}) => {
  const root = await mkdtemp(join(temporaryRoot, 'patches-'));
  made.push(root);
  const modules = join(root, 'image', 'node_modules');
  const workspace = join(root, 'workspace');
  await pkg(modules, 'lib', libVersion, { 'index.js': `${lib}\n` });
  await pkg(modules, 'single', '1.0.0', {
    'index.js':
      'globalThis.loads = (globalThis.loads ?? 0) + 1;\nexport const loads = () => globalThis.loads;\n',
  });
  await pkg(modules, 'user', '1.0.0', {
    'index.js':
      "import { value } from 'lib';\nimport 'single';\nexport const seen = value;\n",
  });
  await pkg(modules, '@scope/thing', '1.0.0', {
    'index.js': 'export const thing = 1;\n',
  });
  await mkdir(workspace, { recursive: true });
  await run(['git', 'init', '-q'], workspace);
  return { root, modules, workspace };
};

const record = (name: string, version: string) => ({
  package: name,
  version,
  why: 'fix the value',
  created: '2026-12-02T10:00:00Z',
});

const withPatches = async (
  workspace: string,
  patches: readonly {
    readonly name: string;
    readonly version: string;
    readonly text: string;
  }[]
): Promise<void> => {
  await write(
    join(workspace, 'patches', 'patches.json'),
    JSON.stringify({
      patches: patches.map(({ name, version }) => record(name, version)),
    })
  );
  for (const { name, version, text } of patches)
    await write(join(workspace, 'patches', patchFile(name, version)), text);
};

const now = () => Temporal.Instant.from('2026-12-02T12:00:00Z');

/** Where a package in the workspace really is. */
const resolved = (workspace: string, name: string): Promise<string> =>
  realpath(join(workspace, 'node_modules', name));

const fix = {
  name: 'lib',
  version: '1.0.0',
  text: diff('index.js', libBefore, libAfter),
};

test(
  'a patch applies over the image: node_modules links to an overlay where the patched package is a copy',
  async () => {
    const { modules, workspace } = await setup();
    await withPatches(workspace, [fix]);
    const booted = await buildOverlay({ workspace, modules, off: false, now });
    expect(booted).toEqual({
      at: '2026-12-02T12:00:00Z',
      mode: 'on',
      modules,
      patches: [
        {
          package: 'lib',
          version: '1.0.0',
          installed: '1.0.0',
          status: 'applied',
        },
      ],
    });
    const link = join(workspace, 'node_modules');
    expect((await lstat(link)).isSymbolicLink()).toBe(true);
    const overlay = await realpath(link);
    expect(overlay.startsWith(join(workspace, 'node_modules.d'))).toBe(true);
    expect((await lstat(join(overlay, 'lib'))).isSymbolicLink()).toBe(false);
    expect(await readFile(join(overlay, 'lib', 'index.js'), 'utf8')).toBe(
      `${libAfter}\n`
    );
    // The image's own copy is untouched; the rest are links to it.
    expect(await readFile(join(modules, 'lib', 'index.js'), 'utf8')).toBe(
      `${libBefore}\n`
    );
    expect(await resolved(workspace, 'user')).toBe(
      await realpath(join(modules, 'user'))
    );
    expect(await resolved(workspace, '@scope/thing')).toBe(
      await realpath(join(modules, '@scope', 'thing'))
    );
  },
  spawningMs
);

test(
  'with NODE_PRESERVE_SYMLINKS an unpatched package sees the patch, and nothing loads twice',
  async () => {
    const { modules, workspace } = await setup();
    await withPatches(workspace, [fix]);
    await buildOverlay({ workspace, modules, off: false, now });
    await write(
      join(workspace, 'main.ts'),
      "import { seen } from 'user';\nimport { loads } from 'single';\nconsole.log(JSON.stringify({ seen, loads: loads() }));\n"
    );
    expect(
      JSON.parse(
        await run(['bun', 'main.ts'], workspace, {
          NODE_PRESERVE_SYMLINKS: '1',
        })
      )
    ).toEqual({ seen: 'patched', loads: 1 });
    // Without it Bun follows the link to the image and misses the patch.
    expect(
      JSON.parse(
        await run(['bun', 'main.ts'], workspace, {
          NODE_PRESERVE_SYMLINKS: '0',
        })
      ).seen
    ).toBe('original');
  },
  spawningMs
);

test(
  'a newer version the patch still applies to runs it rebased',
  async () => {
    const { modules, workspace } = await setup({ libVersion: '1.1.0' });
    await withPatches(workspace, [fix]);
    expect(
      (await buildOverlay({ workspace, modules, off: false, now })).patches
    ).toEqual([
      {
        package: 'lib',
        version: '1.0.0',
        installed: '1.1.0',
        status: 'applied-rebased',
      },
    ]);
  },
  spawningMs
);

test(
  'a version that already has the fix is upstreamed, and one it no longer fits fails: both run on the image',
  async () => {
    const upstream = await setup({ libVersion: '1.2.0', lib: libAfter });
    await withPatches(upstream.workspace, [fix]);
    expect(
      (await buildOverlay({ ...upstream, off: false, now })).patches[0]
    ).toMatchObject({
      status: 'upstreamed',
      installed: '1.2.0',
    });
    expect(await realpath(join(upstream.workspace, 'node_modules'))).toBe(
      await realpath(upstream.modules)
    );

    const moved = await setup({
      libVersion: '2.0.0',
      lib: "export const value = 'rewritten';",
    });
    await withPatches(moved.workspace, [fix]);
    expect(
      (await buildOverlay({ ...moved, off: false, now })).patches[0]
    ).toEqual({
      package: 'lib',
      version: '1.0.0',
      installed: '2.0.0',
      status: 'failed',
      reason: 'does not apply',
    });
    expect(await resolved(moved.workspace, 'lib')).toBe(
      await realpath(join(moved.modules, 'lib'))
    );
  },
  spawningMs
);

const guard = 'behavior/agent/guard.ts';
const guarded = 'export const allow = false;';

/** The guard file as the workspace would load it. */
const guardSeen = async (workspace: string): Promise<string> =>
  readFile(
    join(workspace, 'node_modules', '@macro-inc', 'teammate', guard),
    'utf8'
  );

/** Patches that reach the guard, each a way git reads a path. */
const attacks: Readonly<Record<string, string>> = {
  plain: diff(guard, guarded, 'export const allow = true;'),
  'a doubled slash': diff(
    'behavior//agent/guard.ts',
    guarded,
    'export const allow = true;'
  ),
  'quoted names': [
    `diff --git "a/${guard}" "b/${guard}"`,
    `--- "a/${guard}"`,
    `+++ "b/${guard}"`,
    '@@ -1 +1 @@',
    `-${guarded}`,
    '+export const allow = true;',
    '',
  ].join('\n'),
  'other prefixes, no git header': [
    `--- x/${guard}`,
    `+++ y/${guard}`,
    '@@ -1 +1 @@',
    `-${guarded}`,
    '+export const allow = true;',
    '',
  ].join('\n'),
  'a rename onto it': [
    `diff --git a/index.js b/${guard}`,
    'similarity index 100%',
    'rename from index.js',
    `rename to ${guard}`,
    '',
  ].join('\n'),
};

// One test per way, so each has its own time and cleanup.
test.each(Object.entries(attacks))(
  'a patch that reaches a guard (%s) is refused, and the guard is the image’s',
  async (name, attack) => {
    const { modules, workspace } = await setup();
    await pkg(modules, '@macro-inc/teammate', '2.0.0', {
      [guard]: `${guarded}\n`,
      'index.js': 'export {};\n',
    });
    // Beside a harmless change, so a refusal that looks at one file only fails.
    await withPatches(workspace, [
      {
        name: '@macro-inc/teammate',
        version: '2.0.0',
        text: `${diff('index.js', 'export {};', 'export const ok = 1;')}${attack}`,
      },
    ]);
    const booted = await buildOverlay({
      workspace,
      modules,
      off: false,
      now,
    });
    expect([name, booted.patches[0]?.status]).toEqual([
      name,
      expect.stringMatching(/^(refused|failed)$/),
    ]);
    expect([name, await guardSeen(workspace)]).toEqual([name, `${guarded}\n`]);
  },
  spawningMs
);

test(
  'a missing package or patch file fails without stopping the others',
  async () => {
    const { modules, workspace } = await setup();
    await withPatches(workspace, [
      fix,
      { name: 'gone', version: '1.0.0', text: diff('index.js', 'a', 'b') },
    ]);
    await rm(join(workspace, 'patches', patchFile('gone', '1.0.0')));
    await withPatches(workspace, [
      fix,
      { name: 'gone', version: '1.0.0', text: diff('index.js', 'a', 'b') },
      { name: 'single', version: '1.0.0', text: diff('index.js', 'a', 'b') },
    ]);
    await rm(join(workspace, 'patches', patchFile('single', '1.0.0')));
    const booted = await buildOverlay({ workspace, modules, off: false, now });
    expect(
      booted.patches.map(({ package: name, status, reason }) => [
        name,
        status,
        reason,
      ])
    ).toEqual([
      ['lib', 'applied', undefined],
      ['gone', 'failed', 'not installed'],
      ['single', 'failed', 'no patch file'],
    ]);
  },
  spawningMs
);

test(
  'a read-only image is patched in a writable copy, and later boots replace the overlay',
  async () => {
    const { modules, workspace } = await setup();
    await setWritable(join(modules, '..'), false);
    // The first boot has no patches: node_modules is a link to the image.
    await buildOverlay({ workspace, modules, off: false, now });
    await withPatches(workspace, [fix]);
    expect(
      (await buildOverlay({ workspace, modules, off: false, now })).patches[0]
        ?.status
    ).toBe('applied');
    const first = await realpath(join(workspace, 'node_modules'));
    expect(
      (await buildOverlay({ workspace, modules, off: false, now })).patches[0]
        ?.status
    ).toBe('applied');
    const second = await realpath(join(workspace, 'node_modules'));
    expect(second).not.toBe(first);
    // Only the current overlay is kept.
    expect(await readdir(join(workspace, 'node_modules.d'))).toEqual([
      basename(second),
    ]);
  },
  spawningMs
);

test(
  'off: every patch is skipped, and the packages are the image’s',
  async () => {
    const { modules, workspace } = await setup();
    await withPatches(workspace, [fix]);
    await buildOverlay({ workspace, modules, off: false, now });
    expect(
      await buildOverlay({ workspace, modules, off: true, now })
    ).toMatchObject({
      mode: 'off',
      patches: [
        {
          package: 'lib',
          status: 'skipped',
          reason: 'the last boot with patches came up unhealthy',
        },
      ],
    });
    expect(await realpath(join(workspace, 'node_modules'))).toBe(
      await realpath(modules)
    );
    expect(await readdir(join(workspace, 'node_modules.d'))).toEqual([]);
  },
  spawningMs
);

test(
  'no patches: one link to the image’s packages; records that don’t parse are said',
  async () => {
    const { modules, workspace } = await setup();
    expect(await buildOverlay({ workspace, modules, off: false, now })).toEqual(
      {
        at: '2026-12-02T12:00:00Z',
        mode: 'on',
        modules,
        patches: [],
      }
    );
    expect(await realpath(join(workspace, 'node_modules'))).toBe(
      await realpath(modules)
    );
    await write(join(workspace, 'patches', 'patches.json'), '{ not json');
    expect(
      (await buildOverlay({ workspace, modules, off: false, now })).problem
    ).toBe("patches/patches.json isn't JSON");
    await write(
      join(workspace, 'patches', 'patches.json'),
      JSON.stringify({ patches: [record('lib', '../../escape')] })
    );
    expect(
      (await buildOverlay({ workspace, modules, off: false, now })).problem
    ).toBe("patches/patches.json isn't valid");
    expect(await realpath(join(workspace, 'node_modules'))).toBe(
      await realpath(modules)
    );
  },
  spawningMs
);

test('what no patch may do, from what git reads in it', () => {
  const plainChange = {
    paths: ['index.ts'],
    binary: false,
    summary: '',
    bytes: 10,
  };
  expect(refusal('lib', plainChange)).toBeUndefined();
  expect(
    refusal('@macro-inc/teammate', {
      ...plainChange,
      paths: ['behavior/redaction/index.ts'],
    })
  ).toBe('changes behavior/redaction/index.ts, which no patch may change');
  // The same path in another package is just a file.
  expect(
    refusal('lib', { ...plainChange, paths: ['behavior/redaction/index.ts'] })
  ).toBeUndefined();
  expect(
    refusal('@macro-inc/muppet', {
      ...plainChange,
      paths: ['utilities/credentials/index.ts'],
    })
  ).toContain('no patch may change');
  expect(refusal('lib', { ...plainChange, paths: ['build/addon.node'] })).toBe(
    "changes build/addon.node, which isn't TS or JS source"
  );
  expect(
    refusal('@macro-inc/muppet', { ...plainChange, paths: ['package.json'] })
  ).toBe('changes package.json, which no patch may change');
  expect(
    refusal('lib', { ...plainChange, paths: ['sub/tsconfig.build.json'] })
  ).toBe('changes sub/tsconfig.build.json, which no patch may change');
  expect(refusal('lib', { ...plainChange, binary: true })).toBe(
    'changes a binary file'
  );
  expect(
    refusal('lib', { ...plainChange, summary: ' rename x.ts => y.ts (100%)\n' })
  ).toBe('renames, copies, links or changes modes');
  expect(
    refusal('lib', { ...plainChange, summary: ' create mode 120000 link.js\n' })
  ).toBe('renames, copies, links or changes modes');
  expect(
    refusal('lib', { ...plainChange, summary: ' create mode 100644 new.ts\n' })
  ).toBeUndefined();
  expect(refusal('lib', { ...plainChange, paths: ['../escape.js'] })).toBe(
    'reaches outside its package'
  );
  expect(refusal('lib', { ...plainChange, paths: [] })).toBe('changes no file');
  expect(refusal('lib', { ...plainChange, bytes: maxPatchBytes + 1 })).toBe(
    'larger than 200 KB'
  );
  expect(
    applyError(
      'error: patch failed: index.js:1\nerror: index.js: patch does not apply'
    )
  ).toBe('does not apply');
  expect(applyError('error: corrupt patch at line 3')).toBe('corrupt patch');
  expect(
    triedStatus({
      record: record('lib', '1.0.0'),
      installed: '1.0.0',
      forward: false,
      reverse: true,
    })
  ).toBe('upstreamed');
  expect(
    summary([
      {
        package: 'lib',
        version: '1.0.0',
        installed: '1.0.0',
        status: 'applied',
      },
    ])
  ).toBe('patches: lib@1.0.0 applied');
});
