/**
 * Staging, applying and declining against real repositories: the live
 * checkout and its remote, with a runtime catalog in a folder of its own.
 */
import { afterEach, expect, test } from 'bun:test';
import { readFile } from 'node:fs/promises';
import { join as joinPath } from 'node:path';
import { instant } from '@macro-inc/muppet/utilities/time';
import { passthrough } from '../../../agent/trace.ts';
import { disk, shell } from '../../../context/index.ts';
import { join } from '../../../context/test/fakes.ts';
import {
  decideRestart,
  type RestartRecord,
  restartPending,
} from '../../heartbeat/idle-restart.ts';
import { type Sandbox, sandbox } from '../../heartbeat/test/sandbox.ts';
import { type Migrations, runnerFlags } from '../context.ts';
import {
  applyMigration,
  declineMigration,
  listMigrations,
  type MigrationsContext,
  stageMigration,
} from '../index.ts';
import { readManifest } from '../manifest.ts';
import { ownerTelling } from '../tell.ts';

/** An apply that ran: one refused for uncommitted changes fails the test with its reason. */
const applied = async (...input: Parameters<typeof applyMigration>) => {
  const answered = await applyMigration(...input);
  if ('refused' in answered) throw new Error(answered.reason);
  return answered;
};

const runner = joinPath(import.meta.dir, '..', 'runner.ts');
const fixture = joinPath(import.meta.dir, 'fixtures', '01');
const owner = 'macro|owner@example.com';

const opened: Sandbox[] = [];
afterEach(async () => {
  for (const one of opened.splice(0)) await one.remove();
});

/** A brain with a greeting to rename, a runtime carrying migration 01 (with `main` as its code), and the context over both. */
const brain = async (
  main?: string,
  manifest?: string,
  restart?: Migrations['restartPending']
) => {
  const box = await sandbox();
  opened.push(box);
  await box.theirs('config/greeting.json', '{\n  "hello": "Hi"\n}\n');
  await box.git(box.live, 'pull', '-q', '--rebase', 'origin', 'main');
  const catalog = `${box.root}/runtime/.migrations`;
  await box.write(
    `${catalog}/01/MIGRATION.md`,
    manifest ?? (await readFile(joinPath(fixture, 'MIGRATION.md'), 'utf8'))
  );
  await box.write(
    `${catalog}/01/main.ts`,
    main ?? (await readFile(joinPath(fixture, 'main.ts'), 'utf8'))
  );
  const context: MigrationsContext = {
    disk,
    join,
    clock: box.clock,
    trace: passthrough,
    migrations: {
      root: box.live,
      directory: `${box.live}/.migrations`,
      catalog,
      notes: `${box.live}/state/memory/migrations/pending.json`,
      repository: () => box.repository(),
      run: (path) =>
        shell.run([process.execPath, ...runnerFlags, runner, path, box.live], {
          cwd: box.live,
          timeoutMs: 20_000,
        }),
      lockWaitMs: 1000,
      raise: () => undefined,
      tell: ownerTelling({
        outbox: `${box.root}/run/migrations/tell-owner.jsonl`,
        dm: (text) => box.repository().dm(text),
        trace: passthrough,
        failed: async (error) => {
          throw error;
        },
        afterMs: 60_000,
      }),
      restartPending: restart,
    },
  };
  return { box, context, catalog };
};

/** The brain's record as the remote has it. */
const remoteRecord = async (box: Sandbox) => {
  const read = readManifest(
    await box.git(box.remote, 'show', 'main:.migrations/01/MIGRATION.md')
  );
  if (read.kind !== 'valid') throw new Error(read.error);
  return read.manifest;
};

const changeCommit = async (box: Sandbox): Promise<string> =>
  (
    await box.git(
      box.remote,
      'log',
      '-1',
      '--format=%H',
      '--grep=^Macro-Migration: 1$',
      'main'
    )
  ).trim();

test('apply copies the folder in, runs it, commits the change with its trailer, records it and pushes', async () => {
  const { box, context, catalog } = await brain();
  // A library record not yet committed: committed first, on its own.
  await box.write(`${box.live}/state/memory/notes.md`, 'busy\n');
  expect((await listMigrations(context)).pending).toMatchObject([
    { number: 1, staged: false, askOwner: true },
  ]);

  const answered = await applied(context, { number: 1 });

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
    "migration 01: the library's records first",
  ]);
  const change = await changeCommit(box);
  expect(answered.commit).toBe(change);
  expect(
    (
      await box.git(box.remote, 'show', '--name-only', '--format=', change)
    ).trim()
  ).toBe('config/greeting.json');
  // The record: the source, its answer, and the main.ts that ran; never test/.
  expect(await remoteRecord(box)).toMatchObject({
    status: 'applied',
    decidedAt: '2026-11-09T15:00:00Z',
    decidedBy: 'agent',
    reason: null,
    commit: change,
  });
  expect(await box.git(box.remote, 'show', 'main:.migrations/01/main.ts')).toBe(
    await readFile(`${catalog}/01/main.ts`, 'utf8')
  );
  expect(
    (
      await box.git(
        box.remote,
        'ls-tree',
        '-r',
        '--name-only',
        'main',
        '.migrations'
      )
    ).trim()
  ).toBe('.migrations/01/MIGRATION.md\n.migrations/01/main.ts');
  expect(await listMigrations(context)).toMatchObject({
    pending: [],
    recorded: [{ number: 1, status: 'applied', commit: change }],
  });
  await expect(applyMigration(context, { number: 1 })).rejects.toThrow(
    'already applied'
  );
});

test('apply refuses while the agent has uncommitted changes in what it touches, and changes nothing', async () => {
  const { box, context } = await brain();
  await box.write(`${box.live}/config/greeting.json`, '{"hello": "Hey"}\n');

  expect(await applyMigration(context, { number: 1 })).toEqual({
    number: 1,
    refused: 'uncommitted-changes',
    files: ['config/greeting.json'],
    reason:
      "commit or undo your changes to config/greeting.json first (git's commit), then apply it",
  });
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{"hello": "Hey"}\n'
  );
  expect(await box.exists(`${box.live}/.migrations`)).toBe(false);
  expect((await listMigrations(context)).pending).toMatchObject([
    { number: 1 },
  ]);
});

test('a staged main.ts the agent edits is adapted, and the owner who decided is recorded', async () => {
  const { box, context } = await brain();
  const staged = await stageMigration(context, { number: 1 });
  expect(staged).toEqual({
    path: `${box.live}/.migrations/01`,
    staged: true,
  });
  expect(await stageMigration(context, { number: 1 })).toMatchObject({
    staged: false,
  });
  expect((await listMigrations(context)).pending).toMatchObject([
    { number: 1, staged: true },
  ]);
  const main = `${box.live}/.migrations/01/main.ts`;
  await box.write(
    main,
    ((await box.read(main)) ?? '').replace('greeting: hello', 'welcome: hello')
  );

  const answered = await applied(context, {
    number: 1,
    decidedBy: owner,
  });

  expect(answered.status).toBe('adapted');
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "welcome": "Hi"\n}\n'
  );
  expect(await remoteRecord(box)).toMatchObject({
    status: 'adapted',
    decidedBy: owner,
  });
});

test('a change outside touches is undone and recorded as failed, and can be applied again', async () => {
  const { box, context } = await brain(
    `import { writeFile } from 'node:fs/promises';
export const apply = async (repo: string): Promise<boolean> => {
  await writeFile(\`\${repo}/config/greeting.json\`, '{}\\n');
  await writeFile(\`\${repo}/code.ts\`, 'gone\\n');
  await writeFile(\`\${repo}/stray.md\`, 'new\\n');
  return true;
};
`
  );

  const answered = await applied(context, { number: 1 });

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
  expect(await remoteRecord(box)).toMatchObject({ status: 'failed' });
  // Failed is an answer, not pending.
  expect((await listMigrations(context)).pending).toEqual([]);

  // The agent fixes its copy and tries again.
  await box.write(
    `${box.live}/.migrations/01/main.ts`,
    await readFile(joinPath(fixture, 'main.ts'), 'utf8')
  );
  expect(await applyMigration(context, { number: 1 })).toMatchObject({
    status: 'adapted',
  });
  expect(await remoteRecord(box)).toMatchObject({
    status: 'adapted',
    reason: null,
  });
});

test('a throw fails the migration with its message, and nothing it wrote stays', async () => {
  const { box, context } = await brain(
    `import { writeFile } from 'node:fs/promises';
export const apply = async (repo: string): Promise<boolean> => {
  await writeFile(\`\${repo}/config/greeting.json\`, 'half\\n');
  throw new Error('no greeting here\\nsecond line');
};
`
  );

  expect(await applyMigration(context, { number: 1 })).toMatchObject({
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

  expect(await applyMigration(context, { number: 1 })).toMatchObject({
    status: 'applied',
    reason: 'already in this shape',
    commit: null,
  });
});

test('decline records the reason and who decided, and changes nothing else', async () => {
  const { box, context } = await brain();

  const answered = await declineMigration(context, {
    number: 1,
    reason: "my owner wants 'hello' kept: their scripts read it",
    decidedBy: owner,
  });

  expect(answered).toMatchObject({ status: 'declined', synced: 'pushed' });
  expect(await box.read(`${box.live}/config/greeting.json`)).toBe(
    '{\n  "hello": "Hi"\n}\n'
  );
  expect(await remoteRecord(box)).toMatchObject({
    status: 'declined',
    reason: "my owner wants 'hello' kept: their scripts read it",
    decidedBy: owner,
    commit: null,
  });
  await expect(
    declineMigration(context, { number: 1, reason: 'again' })
  ).rejects.toThrow('already declined');
  await expect(
    declineMigration(context, { number: 2, reason: 'x' })
  ).rejects.toThrow('this runtime carries no migration 02');
  await expect(stageMigration(context, { number: 1 })).rejects.toThrow(
    'already declined'
  );
});

test('a push that rebases the change records the commit the remote has', async () => {
  const { box, context } = await brain();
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

  const answered = await applied(racing, { number: 1 });

  const change = await changeCommit(box);
  expect(answered.commit).toBe(change);
  expect(
    await box.git(box.remote, 'cat-file', '-e', `${change}:owner.md`)
  ).toBe('');
  expect((await remoteRecord(box)).commit).toBe(change);
});

/** Migration 01 as one the agent decides without asking, its owner message saying what it did. */
const decidesItself = async () =>
  (await readFile(joinPath(fixture, 'MIGRATION.md'), 'utf8'))
    .replace(
      /owner_message: >-\n(?: {2}.*\n)+/,
      'owner_message: >-\n  I renamed "hello" to "greeting" in config/greeting.json, as the\n  runtime now reads it. The text is the same.\n'
    )
    .replace('reversible: true\n', 'reversible: true\nask_owner: false\n');

test('what the agent applies itself reaches its owner as one DM when the wake ends', async () => {
  const { box, context } = await brain(undefined, await decidesItself());
  const before = box.sent.length;

  await context.migrations.tell.during(async () => {
    await applied(context, { number: 1 });
    expect(box.sent.length).toBe(before);
  });

  expect(box.sent.slice(before)).toEqual([
    'I answered a change Macro suggested for my own repository, without asking you first:\n\nMigration 01, "config/greeting.json: rename "hello" to "greeting"": I renamed "hello" to "greeting" in config/greeting.json, as the runtime now reads it. The text is the same.',
  ]);
});

test("what bin/agent applies in a process of its own reaches the owner from the agent's process", async () => {
  const { box, context } = await brain(undefined, await decidesItself());
  // `bin/agent applyMigration` from the wake's shell: the same brain and
  // outbox, a process that exits before any DM of its own could go.
  const command: MigrationsContext = {
    ...context,
    migrations: {
      ...context.migrations,
      tell: ownerTelling({
        outbox: `${box.root}/run/migrations/tell-owner.jsonl`,
        dm: async () => {
          throw new Error('the command never sends');
        },
        trace: passthrough,
        failed: async (error) => {
          throw error;
        },
        afterMs: 60_000,
      }),
    },
  };
  const before = box.sent.length;

  await context.migrations.tell.during(() => applied(command, { number: 1 }));

  expect(box.sent.slice(before)).toEqual([
    'I answered a change Macro suggested for my own repository, without asking you first:\n\nMigration 01, "config/greeting.json: rename "hello" to "greeting"": I renamed "hello" to "greeting" in config/greeting.json, as the runtime now reads it. The text is the same.',
  ]);
  await context.migrations.tell.flush();
  expect(box.sent.length).toBe(before + 1);
});

test('a decline the agent made itself reaches its owner with its reason', async () => {
  const { box, context } = await brain(undefined, await decidesItself());
  const before = box.sent.length;

  await context.migrations.tell.during(() =>
    declineMigration(context, {
      number: 1,
      reason: 'My owner asked me to keep "hello".',
    })
  );

  expect(box.sent.slice(before)).toEqual([
    'I answered a change Macro suggested for my own repository, without asking you first:\n\nMigration 01, "config/greeting.json: rename "hello" to "greeting"": I declined it. My owner asked me to keep "hello".',
  ]);
});

test('what its owner decided, or was asked about, is not told back to them', async () => {
  const decidedByOwner = await brain(undefined, await decidesItself());
  const asked = await brain();
  const before = [decidedByOwner.box.sent.length, asked.box.sent.length];

  await decidedByOwner.context.migrations.tell.during(() =>
    applied(decidedByOwner.context, { number: 1, decidedBy: owner })
  );
  await asked.context.migrations.tell.during(() =>
    applied(asked.context, { number: 1 })
  );

  expect(decidedByOwner.box.sent.slice(before[0])).toEqual([]);
  expect(asked.box.sent.slice(before[1])).toEqual([]);
});

/**
 * The guest's runtime updater refuses while the behavior the agent runs
 * differs from HEAD outside `state/` ("the live behavior differs from HEAD",
 * `tooling/teammates_admin/src/guest/transaction`): the diff it takes, between
 * the revision the agent booted on and HEAD.
 */
const behaviorChanges = async (box: Sandbox, booted: string) =>
  (
    await box.git(
      box.live,
      'diff',
      '--name-only',
      booted,
      'HEAD',
      '--',
      '.',
      ':(exclude)state'
    )
  )
    .trim()
    .split('\n')
    .filter((path) => path !== '');

test('an answer restarts the agent onto it once nothing runs, so a runtime update stops refusing', async () => {
  // The heartbeat's restart file, in memory.
  let record: RestartRecord | undefined;
  const armed: string[] = [];
  const now = instant('2026-11-09T15:00:00Z');
  const { box, context } = await brain(
    undefined,
    undefined,
    restartPending({
      locked: (act) => act(),
      read: async () => record,
      write: async (next) => {
        record = next;
      },
      now: () => now,
      arm: async () => {
        armed.push('restart-check');
      },
    })
  );
  // The agent booted a minute ago on this revision.
  const booted = (await box.git(box.live, 'rev-parse', 'HEAD')).trim();
  const startedAt = now.subtract({ minutes: 1 });

  const answered = await applied(context, { number: 1 });

  // What the guest refused on: the change and its record, outside state/.
  expect(await behaviorChanges(box, booted)).toEqual([
    '.migrations/01/MIGRATION.md',
    '.migrations/01/main.ts',
    'config/greeting.json',
  ]);
  const head = (await box.git(box.live, 'rev-parse', 'HEAD')).trim();
  expect(answered.restarting).toBe(true);
  expect(record?.pending).toEqual({
    sha: head,
    branch: 'main',
    since: '2026-11-09T15:00:00Z',
    at: '2026-11-09T15:00:00Z',
  });
  expect(armed).toEqual(['restart-check']);

  // Nothing runs: the process that booted before the answer restarts.
  const limits = {
    guard: Temporal.Duration.from({ minutes: 0 }),
    maxWait: Temporal.Duration.from({ minutes: 30 }),
  };
  expect(
    decideRestart(
      { pending: record?.pending, startedAt, asked: undefined, busy: [], now },
      limits
    )
  ).toEqual({ action: 'restart' });
  // The new process runs HEAD, so the restart is done and nothing differs.
  const restarted = now.add({ seconds: 5 });
  expect(
    decideRestart(
      {
        pending: record?.pending,
        startedAt: restarted,
        asked: now,
        busy: [],
        now: restarted,
      },
      limits
    )
  ).toEqual({ action: 'done' });
  expect(await behaviorChanges(box, head)).toEqual([]);
});

test('without a supervisor an answer records no restart', async () => {
  const { context } = await brain();
  expect((await applied(context, { number: 1 })).restarting).toBe(false);
});
