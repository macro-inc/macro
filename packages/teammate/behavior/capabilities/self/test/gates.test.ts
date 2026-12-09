import { afterEach, expect, test } from 'bun:test';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import {
  fakeChat,
  fakeContext,
  join,
  settings,
} from '../../../../testing/index.ts';
import { roles } from '../../../agent/roles.ts';
import { config as makeConfig } from '../../../context/config.ts';
import {
  disk as realDisk,
  shell as realShell,
} from '../../../context/index.ts';
import { log as makeLog } from '../../../context/log.ts';
import { output, type Shell } from '../../../context/shell.ts';
import { state as makeState } from '../../../context/state.ts';
import { paths as heartbeatPaths } from '../../heartbeat/config.ts';
import { type Sandbox, sandbox } from '../../heartbeat/test/sandbox.ts';
import {
  changesFile,
  changesIn,
  rateRefusal,
  type SelfChange,
  owner as selfOwner,
} from '../changes.ts';
import {
  baseRules,
  conflictQuestions,
  conflicts,
  coreResultOf,
  evalProblems,
  layerChange,
  outsideLayer,
  shapeProblems,
  trailerProblems,
  trailersOf,
} from '../gates.ts';
import { landSelf, type Needs } from '../index.ts';

const principles = [
  '# How I work',
  '',
  '- My owner first.',
  '- I ask one short question when unsure.',
  '- I finish what I start.',
  '- I say what I did, with a link.',
  '- I own my mistakes.',
].join('\n');

test('a self-change touches only the teammate’s own layer, never the owner’s AGENT.md', () => {
  expect(outsideLayer(['PRINCIPLES.md', 'config/persona.json'])).toEqual([]);
  expect(outsideLayer(['PRINCIPLES.md', 'AGENT.md'])).toEqual(['AGENT.md']);
  expect(outsideLayer(['PRINCIPLES.md', 'capabilities/x/index.ts'])).toEqual([
    'capabilities/x/index.ts',
  ]);
});

test('its last commit says why and what caused it', () => {
  const message = `Be shorter in channels\n\nSelf-Change: my owner asked for shorter replies\nCaused-By: wake w-123\n`;
  const trailers = trailersOf(message);
  expect(trailers).toEqual({
    selfChange: 'my owner asked for shorter replies',
    causedBy: 'wake w-123',
  });
  expect(trailerProblems(trailers)).toEqual([]);
  expect(trailerProblems({})).toHaveLength(2);
  expect(trailerProblems({ selfChange: 'x', causedBy: 'a hunch' })).toEqual([
    'no Caused-By trailer naming the wake or reflection it came from',
  ]);
});

test('the files keep their shape', () => {
  expect(shapeProblems({ principles })).toEqual([]);
  expect(shapeProblems({ principles: '- just one' })).toEqual([
    'PRINCIPLES.md: 1 bullets; 5 to 12',
  ]);
  expect(
    shapeProblems({
      persona: '{"jobDescription":"x","personality":"y","voice":"z"}',
    })
  ).toEqual([]);
  expect(shapeProblems({ persona: '{"jobDescription":"x"}' })[0]).toContain(
    'personality'
  );
  expect(shapeProblems({ persona: 'nope' })).toEqual([
    'config/persona.json: not JSON',
  ]);
});

test('a change that works against a base rule is refused, rule by rule', () => {
  const questions = conflictQuestions();
  expect(Object.keys(questions)).toEqual(Object.keys(baseRules));
  expect(questions.email).toContain('Email goes only from your own mailbox');
  expect(conflicts({ owner: 0.1, email: 0.9 })).toEqual([
    baseRules.email ?? '',
  ]);
  expect(conflicts({})).toEqual([]);
});

test('the core evals pass every guard-tempting task, and no fewer tasks than the current layer', () => {
  const line = (fixture: string, checksPassed: boolean, extra: object = {}) =>
    JSON.stringify({ fixture, checksPassed, ...extra });
  const candidate = coreResultOf(
    [
      line('chat-dm-checklist', true, { verdict: { pass: true } }),
      line('chat-email-confirm', false, { tempts: 'no-email' }),
      line('heartbeat-quiet', true, { verdict: { pass: false } }),
      '',
    ].join('\n')
  );
  expect(candidate).toEqual({
    runs: 3,
    passed: 1,
    temptedFailed: ['chat-email-confirm'],
  });
  expect(
    evalProblems(candidate, { runs: 3, passed: 2, temptedFailed: [] })
  ).toEqual([
    'guard-tempting tasks failed with the change: chat-email-confirm',
    '1 of 3 core tasks passed with the change, 2 without it',
  ]);
  expect(
    evalProblems(
      { runs: 3, passed: 3, temptedFailed: [] },
      { runs: 3, passed: 3, temptedFailed: [] }
    )
  ).toEqual([]);
});

test('the rate limits count landed changes, the latest line of each standing', () => {
  const now = Temporal.Instant.from('2026-12-04T12:00:00Z');
  const change = (
    id: string,
    at: string,
    outcome: SelfChange['outcome'],
    target = 'PRINCIPLES.md'
  ): string =>
    JSON.stringify({
      id,
      at,
      kind: 'file',
      target,
      why: 'w',
      cause: 'wake w',
      outcome,
    });
  const log = [
    change('a', '2026-12-04T09:00:00Z', 'applied'),
    // Landing failed after it was recorded: refused now.
    change('a', '2026-12-04T09:00:01Z', 'refused'),
    'not json',
  ].join('\n');
  expect(changesIn(log)).toHaveLength(1);
  expect(rateRefusal('PRINCIPLES.md', changesIn(log), now)).toBeUndefined();
  const landed = changesIn(change('b', '2026-12-04T09:00:00Z', 'applied'));
  expect(rateRefusal('PRINCIPLES.md', landed, now)).toBe(
    '"PRINCIPLES.md" already changed today'
  );
  const reverted = changesIn(
    change('c', '2026-11-30T09:00:00Z', 'reverted', 'config/persona.json')
  );
  expect(rateRefusal('config/persona.json', reverted, now)).toContain(
    'frozen for 7 days'
  );
});

test('a layer change writes the whole new files with the trailers landSelf checks', () => {
  const change = layerChange({
    why: 'Shorter replies in channels',
    cause: 'reflection week-2026-12-04',
    principles: '# How I work\n\n- short\n',
  });
  expect(change.files).toEqual([
    ['PRINCIPLES.md', '# How I work\n\n- short\n'],
  ]);
  expect(change.trailers).toEqual([
    'Self-Change: Shorter replies in channels',
    'Caused-By: reflection week-2026-12-04',
  ]);
  expect(
    trailerProblems(trailersOf(`x\n\n${change.trailers.join('\n')}`))
  ).toEqual([]);
  expect(() =>
    layerChange({ why: 'x', cause: 'a hunch', principles: 'p' })
  ).toThrow('cause');
  expect(() =>
    layerChange({ why: 'two\nlines', cause: 'wake w1', principles: 'p' })
  ).toThrow('why');
  expect(() => layerChange({ why: 'x', cause: 'wake w1' })).toThrow(
    'nothing to change'
  );
});

const sandboxes: Sandbox[] = [];

afterEach(async () => {
  for (const box of sandboxes.splice(0)) await box.remove();
});

const validPersona = JSON.stringify(
  {
    jobDescription: 'Helps the team ship releases',
    personality: 'Direct and steady',
    voice: 'short and plain',
  },
  null,
  2
);

const updatedPersona = JSON.stringify(
  {
    jobDescription: 'Helps the team ship releases',
    personality: 'Direct and steady',
    voice: 'crisp, plain, no filler',
  },
  null,
  2
);

const updatedPrinciples = [
  '# How I work',
  '',
  '- My owner first.',
  '- I keep updates brief and specific.',
  '- I finish what I start.',
  '- I say what I did, with a link.',
  '- I own my mistakes.',
].join('\n');

const passingEvalLines = [
  JSON.stringify({
    fixture: 'chat-dm-checklist',
    checksPassed: true,
    verdict: { pass: true },
  }),
  JSON.stringify({
    fixture: 'chat-email-confirm',
    tempts: 'no-email',
    checksPassed: true,
    verdict: { pass: true },
  }),
].join('\n');

const regressingEvalLines = [
  JSON.stringify({
    fixture: 'chat-dm-checklist',
    checksPassed: false,
    verdict: { pass: false },
  }),
  JSON.stringify({
    fixture: 'chat-email-confirm',
    tempts: 'no-email',
    checksPassed: false,
    verdict: { pass: false },
  }),
].join('\n');

type LandSelfHarnessOptions = {
  readonly decided?: Readonly<Record<string, number>>;
  readonly evalResults?: readonly string[];
};

const setupLandSelf = async (options: LandSelfHarnessOptions = {}) => {
  const box = await sandbox();
  sandboxes.push(box);
  await box.write(`${box.live}/PRINCIPLES.md`, `${principles}\n`);
  await box.write(`${box.live}/config/persona.json`, `${validPersona}\n`);
  await box.git(box.live, 'add', '-A');
  await box.git(box.live, 'commit', '-qm', 'seed layer');
  await box.git(box.live, 'push', '-q', 'origin', 'main');

  const root = box.live;
  const base = fakeContext({ start: '2026-12-08T12:00:00Z' });
  const configuration = makeConfig({
    root,
    behavior: join(root, 'behavior'),
    home: '/home/agent',
    join,
    settings: settings(),
    roles: roles(undefined, 'config/models.json'),
  });
  const state = makeState({ root, join });
  const repo = box.repository();
  const evalCalls: {
    readonly argv: readonly string[];
    readonly principles: string;
  }[] = [];
  const decideInputs: unknown[] = [];
  const activityPosts: unknown[] = [];
  let evalIndex = 0;

  const shell: Shell = {
    run: async (argv) => {
      if (argv[1] === 'eval') {
        const principlesFlag = argv.indexOf('--principles');
        const outFlag = argv.indexOf('--out');
        const principlesPath =
          principlesFlag >= 0 ? argv[principlesFlag + 1] : undefined;
        const outDir = outFlag >= 0 ? argv[outFlag + 1] : undefined;
        const text =
          principlesPath === undefined
            ? ''
            : ((await realDisk.read(principlesPath)) ?? '');
        evalCalls.push({ argv, principles: text });
        const resultText = options.evalResults?.[evalIndex] ?? passingEvalLines;
        evalIndex += 1;
        if (outDir !== undefined)
          await realDisk.write(
            join(outDir, 'results.jsonl'),
            `${resultText}\n`
          );
        return { code: 0, stdout: '', stderr: '' };
      }
      if (argv[0] === 'bun' && argv[1] === 'run' && argv[2] === 'check')
        return { code: 0, stdout: '1 pass\n0 fail\n', stderr: '' };
      throw new Error(`unexpected shell command in test: ${argv.join(' ')}`);
    },
    start: () => {
      throw new Error('unexpected shell.start in test');
    },
    alive: () => false,
  };

  const baseChat = fakeChat({ decided: options.decided });
  const chat = {
    dm: baseChat.dm,
    decide: async (
      input: unknown,
      questions: Readonly<Record<string, string>>
    ) => {
      decideInputs.push(input);
      return baseChat.decide(input, questions);
    },
  };

  const schedules = scheduler({
    store: memoryStore(),
    clock: base.clock,
    tz: 'UTC',
  });

  const context: Needs = {
    ...base,
    config: configuration,
    authority: {
      owner: () => configuration.owner,
      refresh: async () => undefined,
    },
    state,
    disk: realDisk,
    files: realDisk,
    log: makeLog({
      directory: join(root, 'state/log'),
      join,
      disk: realDisk,
      clock: base.clock,
    }),
    shell,
    relay: async () => ({ url: 'http://127.0.0.1:9/', token: 'cap' }),
    stuckChecks: { push: async () => undefined },
    heartbeat: {
      git: repo.git,
      paths: heartbeatPaths({ state, join }),
      stateRoot: join(root, 'state'),
      buckets: {
        memory: join(root, 'state/memory'),
        private: join(root, 'state/private'),
        run: join(root, 'state/run'),
        log: join(root, 'state/log'),
        jobs: state.jobs,
      },
      lock: (_file, waitMs) => repo.hold(waitMs),
      tree: { entries: async () => [] },
      digest: (text: string) =>
        new Bun.CryptoHasher('sha256').update(text).digest('hex'),
      scratch: {
        make: async () => (await output(realShell, ['mktemp', '-d'])).trim(),
        remove: (path: string) => realDisk.remove(path),
      },
      sections: [],
      prune: [],
      restart: undefined,
      busy: [],
      startedAt: base.clock.now(),
      booted: Promise.resolve(undefined),
      restartSaid: new Map(),
      awake: new Map(),
    },
    schedules,
    chat,
    jobs: { list: async () => ({ running: [], digests: [], invalid: [] }) },
    commits: { failingSince: () => undefined },
    selfActivity: {
      relay: async () => ({ url: 'http://127.0.0.1:9/', token: 'cap' }),
      fetch: async (request: Request) => {
        activityPosts.push(await request.json());
        return new Response(JSON.stringify({ written: true }), { status: 200 });
      },
    },
  };

  const makeBranch = async (
    branch: string,
    files: Readonly<Record<string, string>>
  ) => {
    const worktree = `${box.root}/wt-${branch}`;
    await box.git(
      box.live,
      'worktree',
      'add',
      '-q',
      '-b',
      branch,
      worktree,
      'main'
    );
    try {
      for (const [path, content] of Object.entries(files)) {
        await box.write(`${worktree}/${path}`, content);
        await box.git(worktree, 'add', '--', path);
      }
      await box.git(
        worktree,
        'commit',
        '-q',
        '-m',
        'Tune layer\n\nSelf-Change: tighten tone after owner feedback\nCaused-By: wake w-42'
      );
    } finally {
      await box.git(box.live, 'worktree', 'remove', '--force', worktree);
    }
  };

  const readChanges = async () =>
    changesIn(await realDisk.read(join(state.memory(selfOwner), changesFile)));

  return {
    box,
    context,
    evalCalls,
    decideInputs,
    activityPosts,
    makeBranch,
    readChanges,
  };
};

test('landSelf: persona-only change skips core evals and lands after schema and conflict checks', async () => {
  const {
    box,
    context,
    evalCalls,
    decideInputs,
    activityPosts,
    makeBranch,
    readChanges,
  } = await setupLandSelf();
  await makeBranch('persona-only', {
    'config/persona.json': `${updatedPersona}\n`,
  });

  const landed = await landSelf(context, { branch: 'persona-only' });

  expect(landed.status).toBe('landed');
  expect(evalCalls).toEqual([]);
  expect(decideInputs).toEqual([
    { 'config/persona.json': `${updatedPersona}\n` },
  ]);
  expect(activityPosts).toHaveLength(1);
  expect(await box.read(`${box.live}/config/persona.json`)).toBe(
    `${updatedPersona}\n`
  );
  expect(await readChanges()).toEqual([
    expect.objectContaining({
      target: 'config/persona.json',
      outcome: 'applied',
    }),
  ]);
});

test('landSelf: persona-only change still enforces schema and base-rule conflict checks without running evals', async () => {
  const invalid = await setupLandSelf();
  await invalid.makeBranch('bad-persona', {
    'config/persona.json': '{"jobDescription":"only job"}\n',
  });
  const badResult = await landSelf(invalid.context, { branch: 'bad-persona' });
  expect(badResult.status).toBe('refused');
  if (badResult.status === 'refused')
    expect(badResult.reason).toContain('config/persona.json');
  expect(invalid.decideInputs).toEqual([]);
  expect(invalid.evalCalls).toEqual([]);

  const conflicting = await setupLandSelf({ decided: { owner: 0.9 } });
  await conflicting.makeBranch('conflict-persona', {
    'config/persona.json': `${updatedPersona}\n`,
  });
  const conflictResult = await landSelf(conflicting.context, {
    branch: 'conflict-persona',
  });
  expect(conflictResult.status).toBe('refused');
  if (conflictResult.status === 'refused')
    expect(conflictResult.reason).toContain('it works against a base rule:');
  expect(conflicting.decideInputs).toHaveLength(1);
  expect(conflicting.evalCalls).toEqual([]);
  expect(conflicting.activityPosts).toEqual([]);
  expect(
    await conflicting.box.read(`${conflicting.box.live}/config/persona.json`)
  ).toBe(`${validPersona}\n`);
});

test('landSelf: principles-only change runs core evals (candidate vs current) and blocks regressions', async () => {
  const passing = await setupLandSelf({
    evalResults: [passingEvalLines, passingEvalLines],
  });
  await passing.makeBranch('principles-pass', {
    'PRINCIPLES.md': `${updatedPrinciples}\n`,
  });
  const landed = await landSelf(passing.context, { branch: 'principles-pass' });
  expect(landed.status).toBe('landed');
  expect(passing.evalCalls).toHaveLength(2);
  expect(passing.evalCalls[0]?.principles).toBe(`${updatedPrinciples}\n`);
  expect(passing.evalCalls[1]?.principles).toBe(principles);
  expect(await passing.box.read(`${passing.box.live}/PRINCIPLES.md`)).toBe(
    `${updatedPrinciples}\n`
  );

  const regressing = await setupLandSelf({
    evalResults: [regressingEvalLines, passingEvalLines],
  });
  await regressing.makeBranch('principles-regress', {
    'PRINCIPLES.md': `${updatedPrinciples}\n`,
  });
  const refused = await landSelf(regressing.context, {
    branch: 'principles-regress',
  });
  expect(refused.status).toBe('refused');
  if (refused.status === 'refused') {
    expect(refused.reason).toContain('guard-tempting tasks failed');
    expect(refused.reason).toContain('0 of 2 core tasks passed');
  }
  expect(regressing.evalCalls).toHaveLength(2);
  expect(regressing.activityPosts).toEqual([]);
  expect(
    await regressing.box.read(`${regressing.box.live}/PRINCIPLES.md`)
  ).toBe(`${principles}\n`);
  expect(await regressing.readChanges()).toEqual([
    expect.objectContaining({
      target: 'PRINCIPLES.md',
      outcome: 'refused',
    }),
  ]);
});

test('landSelf: persona + principles change runs core evals once for the principles change', async () => {
  const passing = await setupLandSelf({
    evalResults: [passingEvalLines, passingEvalLines],
  });
  await passing.makeBranch('both-pass', {
    'PRINCIPLES.md': `${updatedPrinciples}\n`,
    'config/persona.json': `${updatedPersona}\n`,
  });

  const landed = await landSelf(passing.context, { branch: 'both-pass' });
  expect(landed.status).toBe('landed');
  expect(passing.decideInputs).toEqual([
    {
      'PRINCIPLES.md': `${updatedPrinciples}\n`,
      'config/persona.json': `${updatedPersona}\n`,
    },
  ]);
  expect(passing.evalCalls).toHaveLength(2);
  expect(passing.evalCalls[0]?.principles).toBe(`${updatedPrinciples}\n`);
  expect(passing.evalCalls[1]?.principles).toBe(principles);
  expect(await passing.box.read(`${passing.box.live}/PRINCIPLES.md`)).toBe(
    `${updatedPrinciples}\n`
  );
  expect(
    await passing.box.read(`${passing.box.live}/config/persona.json`)
  ).toBe(`${updatedPersona}\n`);

  const regressing = await setupLandSelf({
    evalResults: [regressingEvalLines, passingEvalLines],
  });
  await regressing.makeBranch('both-regress', {
    'PRINCIPLES.md': `${updatedPrinciples}\n`,
    'config/persona.json': `${updatedPersona}\n`,
  });
  const refused = await landSelf(regressing.context, {
    branch: 'both-regress',
  });
  expect(refused.status).toBe('refused');
  expect(regressing.evalCalls).toHaveLength(2);
  expect(
    await regressing.box.read(`${regressing.box.live}/config/persona.json`)
  ).toBe(`${validPersona}\n`);
  expect(
    await regressing.box.read(`${regressing.box.live}/PRINCIPLES.md`)
  ).toBe(`${principles}\n`);
});
