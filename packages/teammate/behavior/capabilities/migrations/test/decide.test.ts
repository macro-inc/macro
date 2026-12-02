/**
 * Applying and declining against real repositories: the live checkout, its
 * remote, and Macro's side, which commits a request the way agent_git does.
 */
import { afterEach, expect, test } from 'bun:test';
import { readFile } from 'node:fs/promises';
import { join as joinPath } from 'node:path';
import { passthrough } from '../../../agent/claude.ts';
import { disk, shell } from '../../../context/index.ts';
import { join } from '../../../context/test/fakes.ts';
import { type Sandbox, sandbox } from '../../heartbeat/test/sandbox.ts';
import { runnerFlags } from '../context.ts';
import {
  applyMigration,
  declineMigration,
  listMigrations,
  type MigrationsContext,
} from '../index.ts';
import { readManifest } from '../manifest.ts';

const runner = joinPath(import.meta.dir, '..', 'runner.ts');
const fixture = joinPath(import.meta.dir, 'fixtures', '01');
const owner = 'macro|owner@example.com';

const opened: Sandbox[] = [];
afterEach(async () => {
  for (const one of opened.splice(0)) await one.remove();
});

const never: AsyncIterable<void> = {
  [Symbol.asyncIterator]: () => ({ next: () => new Promise(() => undefined) }),
};

/** A brain with a greeting to rename, and the migrations context over it. */
const brain = async () => {
  const box = await sandbox();
  opened.push(box);
  await box.theirs('config/greeting.json', '{\n  "hello": "Hi"\n}\n');
  await box.git(box.live, 'pull', '-q', '--rebase', 'origin', 'main');
  const context: MigrationsContext = {
    disk,
    join,
    clock: box.clock,
    trace: passthrough,
    migrations: {
      root: box.live,
      directory: `${box.live}/.migrations`,
      repository: () => box.repository(),
      run: (main) =>
        shell.run([process.execPath, ...runnerFlags, runner, main, box.live], {
          cwd: box.live,
          timeoutMs: 20_000,
        }),
      lockWaitMs: 1000,
      changes: never,
    },
  };
  return { box, context };
};

/** Macro asks: commits the migration's folder, with its request, to main. */
const request = async (
  box: Sandbox,
  main?: string,
  requestedAt = '2026-12-02T10:00:00Z'
): Promise<void> => {
  const source = await readFile(joinPath(fixture, 'MIGRATION.md'), 'utf8');
  const manifest = source.replace(
    /\n---\n/,
    `\nstatus: requested\nrequested_at: ${requestedAt}\n---\n`
  );
  await box.git(box.other, 'pull', '-q', '--rebase', 'origin', 'main');
  await box.write(`${box.other}/.migrations/01/MIGRATION.md`, manifest);
  await box.write(
    `${box.other}/.migrations/01/main.ts`,
    main ?? (await readFile(joinPath(fixture, 'main.ts'), 'utf8'))
  );
  await box.git(box.other, 'add', '-A');
  await box.git(box.other, 'commit', '-qm', 'migration 01: requested');
  await box.git(box.other, 'push', '-q', 'origin', 'HEAD:main');
};

/** The manifest as the remote has it. */
const remoteManifest = async (box: Sandbox) => {
  const read = readManifest(
    await box.git(box.remote, 'show', 'main:.migrations/01/MIGRATION.md')
  );
  if (read.kind !== 'valid') throw new Error(read.error);
  return read.manifest;
};

test('apply runs main.ts, commits the change with its trailer, records it and pushes', async () => {
  const { box, context } = await brain();
  await request(box);
  // Something the agent was in the middle of: committed first, on its own.
  await box.write(`${box.live}/state/memory/notes.md`, 'busy\n');

  const answered = await applyMigration(context, { number: 1 });

  expect(answered).toMatchObject({
    number: 1,
    status: 'applied',
    reason: null,
    synced: 'pushed',
  });
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "greeting": "Hi"\n}\n'
  );
  const subjects = (await box.subjects(box.remote)).trim().split('\n');
  expect(subjects.slice(0, 3)).toEqual([
    'migration 01: applied',
    'migration 01: config/greeting.json: rename "hello" to "greeting"',
    'migration 01: commit what was pending',
  ]);
  const change = (await box.git(box.remote, 'rev-parse', 'main~1')).trim();
  expect(answered.commit).toBe(change);
  expect(
    await box.git(box.remote, 'log', '-1', '--format=%B', change)
  ).toContain('Macro-Migration: 1');
  expect(
    (
      await box.git(box.remote, 'show', '--name-only', '--format=', change)
    ).trim()
  ).toBe('config/greeting.json');
  expect(await remoteManifest(box)).toMatchObject({
    status: 'applied',
    requestedAt: '2026-12-02T10:00:00Z',
    decidedAt: '2026-11-09T15:00:00Z',
    decidedBy: 'agent',
    reason: null,
    commit: change,
  });
  expect(await listMigrations(context)).toMatchObject([
    { number: 1, status: 'applied', commit: change },
  ]);
  // Answered, it can't be applied again.
  await expect(applyMigration(context, { number: 1 })).rejects.toThrow(
    'only a requested or failed one'
  );
});

test('an edited main.ts is adapted, and the owner who decided is recorded', async () => {
  const { box, context } = await brain();
  await request(box);
  const main = `${box.live}/.migrations/01/main.ts`;
  await box.git(box.live, 'pull', '-q', '--rebase', 'origin', 'main');
  await box.write(
    main,
    ((await box.read(main)) ?? '').replace('greeting: hello', 'welcome: hello')
  );

  const answered = await applyMigration(context, {
    number: 1,
    decidedBy: owner,
  });

  expect(answered.status).toBe('adapted');
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "welcome": "Hi"\n}\n'
  );
  expect(await remoteManifest(box)).toMatchObject({
    status: 'adapted',
    decidedBy: owner,
  });
});

test('a change outside touches is undone and the migration fails', async () => {
  const { box, context } = await brain();
  await request(
    box,
    `import { writeFile } from 'node:fs/promises';
export const apply = async (repo: string): Promise<boolean> => {
  await writeFile(\`\${repo}/config/greeting.json\`, '{}\\n');
  await writeFile(\`\${repo}/code.ts\`, 'gone\\n');
  await writeFile(\`\${repo}/stray.md\`, 'new\\n');
  return true;
};
`
  );

  const answered = await applyMigration(context, { number: 1 });

  expect(answered).toMatchObject({ status: 'failed', commit: null });
  expect(answered.reason).toContain('code.ts');
  expect(answered.reason).toContain('stray.md');
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "hello": "Hi"\n}\n'
  );
  expect(await box.read(`${box.live}/code.ts`)).toBe(
    'one\ntwo\nthree\nfour\nfive\n'
  );
  expect(await box.exists(`${box.live}/stray.md`)).toBe(false);
  expect(await box.git(box.live, 'status', '--porcelain')).toBe('');
  expect(await remoteManifest(box)).toMatchObject({ status: 'failed' });

  // A failed migration can be tried again, here after the agent fixed it.
  await box.write(
    `${box.live}/.migrations/01/main.ts`,
    await readFile(joinPath(fixture, 'main.ts'), 'utf8')
  );
  expect((await applyMigration(context, { number: 1 })).status).toBe('adapted');
});

test('a throw fails the migration with its message, and nothing it wrote stays', async () => {
  const { box, context } = await brain();
  await request(
    box,
    `import { writeFile } from 'node:fs/promises';
export const apply = async (repo: string): Promise<boolean> => {
  await writeFile(\`\${repo}/config/greeting.json\`, 'half\\n');
  throw new Error('no greeting here\\nsecond line');
};
`
  );

  const answered = await applyMigration(context, { number: 1 });

  expect(answered).toMatchObject({
    status: 'failed',
    reason: 'no greeting here',
    commit: null,
  });
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "hello": "Hi"\n}\n'
  );
});

test('a migration with nothing to change is applied with no commit', async () => {
  const { box, context } = await brain();
  await box.theirs('config/greeting.json', '{\n  "greeting": "Hi"\n}\n');
  await request(box);

  expect(await applyMigration(context, { number: 1 })).toMatchObject({
    status: 'applied',
    reason: 'already in this shape',
    commit: null,
  });
});

test('decline records the reason and who decided, and changes nothing else', async () => {
  const { box, context } = await brain();
  await request(box);

  const answered = await declineMigration(context, {
    number: 1,
    reason: "my owner wants 'hello' kept: their scripts read it",
    decidedBy: owner,
  });

  expect(answered).toMatchObject({ status: 'declined', synced: 'pushed' });
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "hello": "Hi"\n}\n'
  );
  expect(await remoteManifest(box)).toMatchObject({
    status: 'declined',
    reason: "my owner wants 'hello' kept: their scripts read it",
    decidedBy: owner,
    commit: null,
  });
  await expect(
    declineMigration(context, { number: 1, reason: 'again' })
  ).rejects.toThrow('only a requested or failed one');
  await expect(
    declineMigration(context, { number: 2, reason: 'x' })
  ).rejects.toThrow('there is no migration 02');
});

test('a push that rebases the change records the commit the remote has', async () => {
  const { box, context } = await brain();
  await request(box);
  // The owner pushes while the migration runs, so the push first rebases.
  const run = context.migrations.run;
  const racing: MigrationsContext = {
    ...context,
    migrations: {
      ...context.migrations,
      run: async (main) => {
        const ran = await run(main);
        await box.theirs('owner.md', 'mine\n');
        return ran;
      },
    },
  };

  const answered = await applyMigration(racing, { number: 1 });

  const change = (
    await box.git(
      box.remote,
      'log',
      '-1',
      '--format=%H',
      '--grep=^Macro-Migration: 1$',
      'main'
    )
  ).trim();
  expect(answered.commit).toBe(change);
  expect(
    await box.git(box.remote, 'cat-file', '-e', `${change}:owner.md`)
  ).toBe('');
  expect((await remoteManifest(box)).commit).toBe(change);
});
