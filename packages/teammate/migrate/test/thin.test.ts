import { afterAll, expect, test } from 'bun:test';
import {
  cp,
  lstat,
  mkdir,
  mkdtemp,
  readlink,
  rm,
  unlink,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import teammatePackage from '../../package.json' with { type: 'json' };
import history from '../starter-history.json' with { type: 'json' };
import {
  blobId,
  manifestId,
  migrate,
  readTemplate,
  standingOf,
} from '../thin.ts';

// Teammate repositories as the server seeded them from real template
// versions, plus what a teammate adds while it works: its memory, an
// instruction from its owner, and a capability of its own.

const monorepo = join(import.meta.dir, '..', '..', '..', '..');
const template = join(monorepo, 'packages', 'starter-agent');
const scratch = await mkdtemp(join(tmpdir(), 'teammate-thin-test-'));
afterAll(() => rm(scratch, { recursive: true, force: true }));

const run = async (cwd: string, ...argv: string[]): Promise<string> => {
  const child = Bun.spawn(argv, {
    cwd,
    stdout: 'pipe',
    stderr: 'pipe',
    env: {
      ...process.env,
      // CI's blobless checkout fetches old blobs through the system's git
      // helpers, which the Nix shell's library path breaks.
      LD_LIBRARY_PATH: undefined,
      GIT_AUTHOR_NAME: 'Test',
      GIT_AUTHOR_EMAIL: 'test@example.com',
      GIT_COMMITTER_NAME: 'Test',
      GIT_COMMITTER_EMAIL: 'test@example.com',
    },
  });
  const [out, error, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  if (code !== 0) throw new Error(`${argv.join(' ')}: ${error}`);
  return out;
};

const write = async (path: string, text: string) => {
  await mkdir(dirname(path), { recursive: true });
  await Bun.write(path, text);
};

/** Fat layouts keep their capabilities in `behavior/capabilities`. */
const ownCapability = `import type { Context } from '../../context/index.ts';

/** The weather where the owner is. */
export const weather = async (context: Context) => context;
`;

/** What an owner asked for, with a heading of its own inside the section. */
const portedCapability = `import { tide } from './tide.ts';

export const capability = { name: 'tides', tide };
`;

const instruction =
  '- 2026-11-28: Post the launch summary every Friday.\n\n## From the owner\n\n- Never email clients.';

/** A repository seeded from the template at `commit`, after some work. */
const seededAt = async (commit: string, name: string): Promise<string> => {
  const root = join(scratch, name);
  await mkdir(root, { recursive: true });
  const archive = join(scratch, `${name}.tar`);
  await run(
    monorepo,
    'git',
    'archive',
    '-o',
    archive,
    commit,
    'packages/starter-agent'
  );
  await run(root, 'tar', '-xf', archive, '--strip-components=2');
  // The server seeds a symlink as its target's contents.
  const claude = join(root, 'CLAUDE.md');
  if ((await lstat(claude).catch(() => undefined))?.isSymbolicLink()) {
    const target = join(root, await readlink(claude));
    await unlink(claude);
    await cp(target, claude);
  }
  await cp(join(root, 'agent.example.json'), join(root, 'agent.json'));
  await write(
    join(root, 'state/memory/identity/identity.md'),
    '# Ada\n\nI keep the launch on track.\n'
  );
  await write(
    join(root, 'state/memory/shared/notes.md'),
    '- The launch is on Friday.\n'
  );
  const agent = await Bun.file(join(root, 'AGENT.md')).text();
  await Bun.write(
    join(root, 'AGENT.md'),
    agent.replace('None yet.', instruction)
  );
  const fat = await Bun.file(join(root, 'behavior/index.ts')).exists();
  if (fat) {
    await write(
      join(root, 'behavior/capabilities/weather/index.ts'),
      ownCapability
    );
    await write(
      join(root, 'behavior/capabilities/tides/tide.ts'),
      'export const tide = () => "high";\n'
    );
    // One already written the thin way loads as it is.
    await write(
      join(root, 'behavior/capabilities/tides/index.ts'),
      portedCapability
    );
    await Bun.write(
      join(root, 'behavior/index.ts'),
      `${await Bun.file(join(root, 'behavior/index.ts')).text()}\nexport * from './capabilities/weather/index.ts';\n`
    );
  } else
    await write(
      join(root, 'capabilities/weather/index.ts'),
      'export const capability = { name: "weather" };\n'
    );
  await run(root, 'git', 'init', '-q', '-b', 'main');
  await run(root, 'git', 'add', '-A');
  await run(root, 'git', 'commit', '-q', '-m', 'Seed');
  return root;
};

const fixtures = [
  // The template a teammate made on 2026-11-25 got.
  { commit: 'b368800bd4a', name: 'november-25', fat: true },
  // Before the prompts moved into files (#12547).
  { commit: '65483ad035f', name: 'before-prompt-files', fat: true },
  // Before persona as data and own capabilities (#12561).
  { commit: '40dd79ef1d8', name: 'before-persona-data', fat: false },
];

for (const fixture of fixtures)
  test(`a repository seeded ${fixture.name} keeps who it is and drops what the template gave it`, async () => {
    const repository = await seededAt(fixture.commit, fixture.name);
    const head = (await run(repository, 'git', 'rev-parse', 'HEAD')).trim();

    const dry = await migrate({ repository, template });
    expect(dry.applied).toBe(false);
    expect((await run(repository, 'git', 'rev-parse', 'HEAD')).trim()).toBe(
      head
    );
    expect(dry.plan.problems).toEqual([]);
    expect(dry.plan.charterEdited).toBe(false);
    // A dry run leaves even the object store alone.
    await expect(
      run(repository, 'git', 'cat-file', '-e', dry.commit ?? '')
    ).rejects.toThrow();
    expect(dry.plan.standing).toBe(
      `## Standing instructions\n\n${instruction}\n`
    );
    expect(dry.plan.kept).toEqual(
      expect.arrayContaining([
        'agent.json',
        'state/memory/identity/identity.md',
        'state/memory/shared/notes.md',
      ])
    );
    if (fixture.fat) {
      expect(dry.plan.moved).toEqual([
        {
          from: 'behavior/capabilities/tides/index.ts',
          to: 'capabilities/tides/index.ts',
        },
        {
          from: 'behavior/capabilities/tides/tide.ts',
          to: 'capabilities/tides/tide.ts',
        },
      ]);
      // Registering weather edited a template file, and weather itself would
      // not load: both are named, then dropped (history keeps them).
      expect([...dry.plan.changed].sort()).toEqual([
        'behavior/capabilities/weather/index.ts',
        'behavior/index.ts',
      ]);
      expect(dry.blockers.map((blocker) => blocker.path).sort()).toEqual([
        'behavior/capabilities/weather/index.ts',
        'behavior/index.ts',
      ]);
      await expect(
        migrate({ repository, template, apply: true })
      ).rejects.toThrow('not applied');
      expect(dry.plan.porting).toEqual([
        {
          path: 'capabilities/weather',
          reason:
            'index.ts exports no `capability`; index.ts imports ../../context/index.ts',
        },
      ]);
    } else {
      expect(dry.plan.kept).toContain('capabilities/weather/index.ts');
      expect(dry.plan.changed).toEqual([]);
      expect(dry.blockers).toEqual([]);
    }

    const applied = await migrate({
      repository,
      template,
      apply: true,
      dropChanged: fixture.fat,
    });
    expect(applied.applied).toBe(true);
    const files = (await run(repository, 'git', 'ls-files')).split('\n');
    expect(files.filter((path) => path.startsWith('behavior/'))).toEqual([]);
    expect(await Bun.file(join(repository, 'AGENT.md')).text()).toBe(
      dry.plan.standing
    );
    expect(await Bun.file(join(repository, 'cli.ts')).text()).toBe(
      await Bun.file(join(template, 'cli.ts')).text()
    );
    const manifest = await Bun.file(join(repository, 'package.json')).json();
    expect(manifest.teammate).toBe(teammatePackage.version);
    expect(manifest.dependencies).toBeUndefined();
    expect(
      await Bun.file(join(repository, 'capabilities/weather/index.ts')).exists()
    ).toBe(!fixture.fat);
    // What the move left out, for the teammate to tell its owner and itself.
    expect(
      await Bun.file(
        join(repository, 'state/memory/migration/moved.json')
      ).json()
    ).toEqual({
      from: head,
      version: teammatePackage.version,
      dropped: fixture.fat ? ['behavior/index.ts'] : [],
      unloadable: fixture.fat ? ['weather'] : [],
    });
    if (fixture.fat) {
      expect(
        await Bun.file(join(repository, 'capabilities/tides/tide.ts')).exists()
      ).toBe(true);
      expect(
        await run(repository, 'git', 'log', '-1', '--format=%b')
      ).toContain('- behavior/index.ts');
    }
    expect(
      await Bun.file(join(repository, 'config/screen.json')).exists()
    ).toBe(true);
    expect(
      (
        await run(repository, 'git', 'log', '-1', '--format=%s%n%an <%ae>')
      ).trim()
    ).toBe('Move to @macro-inc/teammate\nMacro <agents@macro.com>');
    expect((await run(repository, 'git', 'status', '--porcelain')).trim()).toBe(
      ''
    );

    // Run again (a later rollout), it has nothing left to do.
    const again = await migrate({ repository, template, apply: true });
    expect(again.commit).toBeUndefined();
  }, 60_000);

test('on a bare repository it moves the branch it is given', async () => {
  const seeded = await seededAt('b368800bd4a', 'bare-source');
  const repository = join(scratch, 'bare.git');
  await run(scratch, 'git', 'clone', '-q', '--bare', seeded, repository);
  const outcome = await migrate({
    repository,
    template,
    ref: 'main',
    apply: true,
    dropChanged: true,
  });
  expect(outcome.ref).toBe('refs/heads/main');
  expect((await run(repository, 'git', 'rev-parse', 'main')).trim()).toBe(
    outcome.commit ?? ''
  );
  await expect(migrate({ repository, template, ref: 'v1' })).rejects.toThrow();
}, 60_000);

test('a dry run works on a linked worktree, and a template must carry the runtime', async () => {
  const seeded = await seededAt('40dd79ef1d8', 'worktree-source');
  const linked = join(scratch, 'linked');
  await run(seeded, 'git', 'worktree', 'add', '-q', '-b', 'side', linked);
  const outcome = await migrate({ repository: linked, template });
  expect(outcome.ref).toBe('refs/heads/side');
  expect(outcome.commit).toBeDefined();
  const empty = join(scratch, 'empty-template');
  await mkdir(empty, { recursive: true });
  await expect(readTemplate(empty)).rejects.toThrow('no cli.ts');
}, 60_000);

test('a capability needing a package the runtime lacks is set aside, and an edited charter is named', async () => {
  const repository = await seededAt('b368800bd4a', 'packages-and-charter');
  await write(
    join(repository, 'behavior/capabilities/charts/index.ts'),
    `import type { Chart } from 'chart-types-not-installed'
import { draw } from 'chart-lib-not-installed'
import { z } from 'zod'

export const capability = { name: 'charts', draw, z } satisfies Chart
`
  );
  // One own capability may import another that moves, not one set aside.
  await write(
    join(repository, 'behavior/capabilities/forecasts/index.ts'),
    "import { capability as tides } from '../tides/index.ts';\n\nexport const capability = { name: 'forecasts', tides };\n"
  );
  await write(
    join(repository, 'behavior/capabilities/gauges/index.ts'),
    "import { capability as charts } from '../charts/index.ts';\n\nexport const capability = { name: 'gauges', charts };\n"
  );
  // Strings and calls that read like imports are not.
  await write(
    join(repository, 'behavior/capabilities/notes/index.ts'),
    `const greeting = Buffer.from('aGk=', 'base64');
const footer = "sent from 'Macro'";

export const capability = { name: 'notes', greeting, footer };
`
  );
  const agent = await Bun.file(join(repository, 'AGENT.md')).text();
  await Bun.write(
    join(repository, 'AGENT.md'),
    agent.replace('# Your charter', '# My charter')
  );
  await run(repository, 'git', 'add', '-A');
  await run(repository, 'git', 'commit', '-q', '-m', 'Charts');
  const head = (await run(repository, 'git', 'rev-parse', 'HEAD')).trim();

  const applied = await migrate({
    repository,
    template,
    apply: true,
    dropChanged: true,
  });
  expect(applied.plan.charterEdited).toBe(true);
  // The owner's own heading inside the instructions stays.
  expect(applied.plan.standing).toBe(
    `## Standing instructions\n\n${instruction}\n`
  );
  expect(
    await Bun.file(join(repository, 'capabilities/forecasts/index.ts')).exists()
  ).toBe(true);
  expect(applied.plan.porting).toContainEqual({
    path: 'capabilities/charts',
    reason:
      'index.ts imports chart-lib-not-installed, chart-types-not-installed, which the runtime lacks',
  });
  expect(applied.plan.porting.map((item) => item.path)).not.toContain(
    'capabilities/notes'
  );
  // Tides imports nothing the runtime lacks, so it moves.
  expect(
    await Bun.file(join(repository, 'capabilities/tides/index.ts')).exists()
  ).toBe(true);
  expect(
    await Bun.file(join(repository, 'state/memory/migration/moved.json')).json()
  ).toEqual({
    from: head,
    version: teammatePackage.version,
    dropped: ['AGENT.md', 'behavior/index.ts'],
    unloadable: ['charts', 'gauges', 'weather'],
  });
  expect(await run(repository, 'git', 'log', '-1', '--format=%b')).toContain(
    'git show HEAD^:AGENT.md'
  );
}, 60_000);

test('a repository already moved is not changed by a later version', async () => {
  const repository = await seededAt('40dd79ef1d8', 'repinned');
  await migrate({ repository, template, apply: true, version: '0.1.0' });
  const manifest = await Bun.file(join(repository, 'package.json')).json();
  expect(manifest.teammate).toBe('0.1.0');
  const later = await migrate({ repository, template, version: '0.9.0' });
  expect(later.plan.changed).toEqual([]);
  expect(later.blockers).toEqual([]);
  // Moved by an older template too, whatever else its package.json held.
  const older = await run(
    monorepo,
    'git',
    'show',
    '65483ad035f:packages/starter-agent/package.json'
  );
  expect(history.manifests).toContain(
    manifestId(
      new TextEncoder().encode(
        `${JSON.stringify({ ...JSON.parse(older), teammate: '0.0.1' }, null, 2)}\n`
      )
    )
  );
}, 60_000);

test('charter text an owner edited is reported, and only the standing instructions are kept', async () => {
  const charter = await run(
    monorepo,
    'git',
    'show',
    '65483ad035f:packages/starter-agent/AGENT.md'
  );
  expect(standingOf(charter)).toEqual({
    standing: '## Standing instructions\n\nNone yet.\n',
    charterEdited: false,
  });
  expect(
    standingOf(charter.replace('# Your charter', '# My charter'))?.charterEdited
  ).toBe(true);
  expect(standingOf('## Standing instructions\n\n- Be brief.\n')).toEqual({
    standing: '## Standing instructions\n\n- Be brief.\n',
    charterEdited: false,
  });
  // A thin AGENT.md is all the owner's, headings and all.
  expect(
    standingOf(
      '## Standing instructions\n\n- Be brief.\n\n## Clients\n\n- No email.\n'
    )
  ).toEqual({
    standing:
      '## Standing instructions\n\n- Be brief.\n\n## Clients\n\n- No email.\n',
    charterEdited: false,
  });
  expect(standingOf('# Notes\n')).toBeUndefined();
});

test('the template history knows every file the current template seeds', async () => {
  const known = new Set(history.blobs);
  const unknown = (await readTemplate(template))
    .filter((file) => !known.has(blobId(file.content)))
    .map((file) => file.path);
  // Fix: `bun migrate/starter-history.ts` from packages/teammate.
  expect(unknown).toEqual([]);
  const manifest = (await readTemplate(template)).find(
    (file) => file.path === 'package.json'
  );
  expect(history.manifests).toContain(
    manifestId(manifest?.content ?? new Uint8Array())
  );
});
