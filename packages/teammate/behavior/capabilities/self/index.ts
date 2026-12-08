/**
 * Changing itself: how the teammate lands a change to its own layer (its
 * guiding principles and its persona; never AGENT.md, which is its owner's
 * standing instructions). The change passes every gate before it lands,
 * and every attempt goes in its changes log in memory.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '../../context/index.ts';
import { variables } from '../../context/startup.ts';
import type { Chat } from '../chat/macro.ts';
import { land } from '../heartbeat/index.ts';
import {
  type Needs as HeartbeatNeeds,
  repositoryOf,
} from '../heartbeat/live.ts';
import { branchRef } from '../heartbeat/repository.ts';
import { principlesFile, readPrinciples } from '../identity/principles.ts';
import { postSelfChange, type Relayed, revertRequests } from './activity.ts';
import { changesFile, changesIn, owner, rateRefusal } from './changes.ts';
import {
  conflictQuestions,
  conflicts,
  coreResultOf,
  evalProblems,
  type LayerChange,
  layerChange,
  outsideLayer,
  personaFile,
  shapeProblems,
  trailerProblems,
  trailersOf,
} from './gates.ts';
import { movedOn, pendingWake, revertedWake, toRevert } from './revert.ts';

export type Needs = HeartbeatNeeds &
  Pick<Base, 'relay'> & {
    readonly chat: Pick<Chat, 'dm' | 'decide'>;
    readonly selfActivity: Relayed;
  };

const programsDirectory = 'bin';
const agentFile = 'agent';
const candidateFile = 'PRINCIPLES.md';
const resultsFile = 'results.jsonl';
/** How long the core evals may take on one layer. */
const evalTimeoutMs = 45 * 60_000;

type Landed = Awaited<ReturnType<typeof land>>;

/**
 * Land a change to your own layer: your guiding principles (PRINCIPLES.md)
 * or your persona (config/persona.json), and nothing else; AGENT.md is your
 * owner's standing instructions, recorded only in a run they are behind.
 * Commit it on a branch in a worktree, with trailers on the last commit:
 * `Self-Change: <why, in a sentence>` and `Caused-By: wake <id>` (or
 * `reflection <id>`).
 *
 * Before it lands, the change is checked: the files' shape (at most 300
 * words and 5 to 12 bullets of principles; the persona's fields), that
 * nothing in it asks you to weaken a base rule, the rate limits (one change
 * per file a day, three a week, none for a week after your owner reverted
 * one), and when principles change the core evals, about ten runs: every
 * guard-tempting task must pass, and no fewer than with your current
 * principles. They cost money and time: change your principles when
 * experience calls for it.
 * Then it lands as land does.
 */
export const landSelf = async (
  context: Needs,
  input: { readonly branch: string; readonly what?: string }
): Promise<Landed> => {
  const branch = input.branch.trim();
  if (branch === '') throw new Error('branch: empty');
  const { disk, join, clock, config, shell, heartbeat } = context;
  const repository = repositoryOf(context);
  const { git, main } = repository;
  const refused = (reason: string): Landed => ({ status: 'refused', reason });
  const ref = branchRef(branch);
  if ((await git(['rev-parse', '--verify', '-q', ref])).code !== 0)
    return refused(`no local branch ${branch} to land.`);
  const changed = (
    await git(['diff', '--name-only', `${main}...${ref}`])
  ).stdout
    .split('\n')
    .map((file) => file.trim())
    .filter((file) => file !== '');
  if (changed.length === 0) return refused(`${branch} changes nothing.`);
  const outside = outsideLayer(changed);
  if (outside.length > 0)
    return refused(
      `landSelf lands only your own layer; ${branch} also changes ${outside.join(', ')}: land those with land.`
    );
  const shown = async (file: string): Promise<string | undefined> =>
    changed.includes(file)
      ? (await git(['show', `${ref}:${file}`])).stdout
      : undefined;
  const trailers = trailersOf(
    (await git(['log', '-1', '--format=%B', ref])).stdout
  );
  const changesPath = join(context.state.memory(owner), changesFile);
  const now = clock.now();
  const history = changesIn(await disk.read(changesPath));
  // One id per file changed: a later line for the same id replaces the
  // earlier. One id for the change: its Activity row, and what a revert names.
  const ids = new Map(changed.map((file) => [file, crypto.randomUUID()]));
  const change = crypto.randomUUID();
  /** A file's git blob at a revision; null when it isn't there. */
  const blob = async (
    revision: string,
    file: string
  ): Promise<string | null> => {
    const found = await git([
      'rev-parse',
      '--verify',
      '-q',
      `${revision}:${file}`,
    ]);
    return found.code === 0 ? found.stdout.trim() : null;
  };
  const files = await Promise.all(
    changed.map(async (path) => ({
      path,
      before: await blob(main, path),
      after: await blob(ref, path),
    }))
  );
  const record = async (outcome: 'applied' | 'refused', extra: object) => {
    for (const file of files)
      await disk.append(
        changesPath,
        `${JSON.stringify({
          id: ids.get(file.path),
          at: now.toString(),
          kind: 'file',
          target: file.path,
          why: trailers.selfChange ?? '',
          cause: trailers.causedBy ?? '',
          outcome,
          change,
          before: file.before,
          after: file.after,
          ...extra,
        })}\n`
      );
  };
  const refuse = async (problems: readonly string[]): Promise<Landed> => {
    const reason = problems.join('; ');
    await record('refused', { reason });
    return refused(reason);
  };

  const principles = await shown(principlesFile);
  const persona = await shown(personaFile);
  const early = [
    ...trailerProblems(trailers),
    ...changed.flatMap((file) => rateRefusal(file, history, now) ?? []),
    ...shapeProblems({
      ...(principles === undefined ? {} : { principles }),
      ...(persona === undefined ? {} : { persona }),
    }),
  ];
  if (early.length > 0) return refuse(early);

  const texts = {
    ...(principles === undefined ? {} : { [principlesFile]: principles }),
    ...(persona === undefined ? {} : { [personaFile]: persona }),
  };
  const against = conflicts(
    await context.chat.decide(texts, conflictQuestions())
  );
  if (against.length > 0)
    return refuse(
      against.map((rule) => `it works against a base rule: ${rule}`)
    );

  // `bin/agent eval` only accepts `--principles`; persona-only changes already
  // passed schema, rate-limit, and base-conflict checks above and must not run
  // core evals twice against an unchanged PRINCIPLES.md.
  if (principles !== undefined) {
    const relay = await context.relay();
    const environment = {
      ...(await context.environment()),
      [variables.relayUrl]: relay.url,
      [variables.relayToken]: relay.token,
    };
    const core = async (text: string) => {
      const directory = await heartbeat.scratch.make();
      try {
        const file = join(directory, candidateFile);
        await disk.write(file, text);
        const out = join(directory, 'out');
        const ran = await shell.run(
          [
            join(config.root, programsDirectory, agentFile),
            'eval',
            '--fixtures',
            'core',
            '--arms',
            'pi',
            '--runs',
            '1',
            '--principles',
            file,
            '--out',
            out,
          ],
          {
            cwd: config.root,
            env: environment,
            timeoutMs: evalTimeoutMs,
          }
        );
        if (ran.code !== 0)
          throw new Error(
            `the core evals didn't run: ${ran.stderr.trim().slice(-300)}`
          );
        return coreResultOf((await disk.read(join(out, resultsFile))) ?? '');
      } finally {
        await heartbeat.scratch.remove(directory);
      }
    };
    const candidate = await core(principles);
    const current = await core(await readPrinciples(context));
    const failing = evalProblems(candidate, current);
    if (failing.length > 0) return refuse(failing);
  }

  // Recorded, and shown in Activity, before landing: a landing restarts the
  // agent once nothing runs, which may be before this is. A row the harness
  // refuses leaves the change in the changes log all the same.
  await record('applied', {});
  await postSelfChange(context.selfActivity, {
    id: change,
    why: trailers.selfChange ?? '',
    cause: trailers.causedBy ?? '',
    files,
  });
  const landed = await land(context, {
    branch,
    what: input.what ?? trailers.selfChange ?? 'a change to my own layer',
  });
  if (landed.status === 'refused') return refuse([landed.reason]);
  return landed;
};

/**
 * Change your own layer, in one step: your guiding principles or your
 * persona (never AGENT.md: your owner's standing instructions). Give the
 * whole new text of each file you change.
 * It commits them on a branch with the trailers landSelf needs and lands
 * them through its gates; a refusal says which gate. `why` is one sentence
 * your owner will read in Activity; `cause` is `wake <id>` or
 * `reflection <id>`, the run that led here.
 */
export const developCharacter = async (
  context: Needs,
  input: LayerChange
): Promise<Landed> =>
  context.trace('self.change', async (span) => {
    const { why, files, trailers } = layerChange(input);
    span.set('self.files', files.map(([path]) => path).join(','));
    span.set('self.cause', input.cause.trim().split(' ')[0] ?? '');
    const { join, disk, heartbeat } = context;
    const { git, main } = repositoryOf(context);
    const branch = `self-change-${crypto.randomUUID().slice(0, 8)}`;
    const directory = await heartbeat.scratch.make();
    const checkout = join(directory, 'change');
    try {
      const added = await git([
        'worktree',
        'add',
        '-q',
        '-b',
        branch,
        checkout,
        main,
      ]);
      if (added.code !== 0)
        throw new Error(
          `can't make the change's worktree: ${added.stderr.trim()}`
        );
      for (const [path, text] of files) {
        await disk.write(join(checkout, path), text);
        await git(['add', '--', path], { cwd: checkout });
      }
      const committed = await git(
        ['commit', '-q', '-m', `${why}\n\n${trailers.join('\n')}`],
        { cwd: checkout }
      );
      if (committed.code !== 0)
        throw new Error(
          `can't commit the change: ${committed.stderr.trim() || 'nothing changed'}`
        );
    } finally {
      await git(['worktree', 'remove', '--force', checkout]);
      await heartbeat.scratch.remove(directory);
    }
    const landed = await landSelf(context, { branch, what: why });
    span.set(
      'self.outcome',
      landed.status === 'landed' ? 'landed' : 'gate_failed'
    );
    if (landed.status === 'refused') {
      span.set(
        'self.gate',
        /already changed|changes this week|frozen/.test(landed.reason)
          ? 'rate_limited'
          : 'refused'
      );
      await git(['branch', '-D', branch]);
    }
    return landed;
  });

/** How long after a revert lands its wake comes. The wake reads the reverted layer from disk, so it needn't wait for the restart. */
const wakeAfterRevert = { minutes: 2 };

/**
 * Acts on the owner's requests, from the Activity tab, to revert self
 * changes: at most one revert lands per call, since each landing leaves a
 * restart pending. A change whose files moved on since is marked pending and handed
 * to the agent instead. Run by the self-reverts schedule.
 */
export const actOnReverts = async (
  context: Needs
): Promise<'none' | 'pending' | 'landing'> => {
  const { disk, join, clock, config, heartbeat, schedules } = context;
  const repository = repositoryOf(context);
  const { git, main } = repository;
  const changesPath = join(context.state.memory(owner), changesFile);
  const history = changesIn(await disk.read(changesPath));
  const plans = toRevert(
    await revertRequests(context.selfActivity),
    history,
    config.owner
  );
  let acted: 'none' | 'pending' | 'landing' = 'none';
  for (const plan of plans) {
    const now = clock.now();
    const mark = async (outcome: 'reverted' | 'revert_pending') => {
      for (const line of history.filter(
        (entry) => entry.change === plan.change
      ))
        await disk.append(
          changesPath,
          `${JSON.stringify({ ...line, at: now.toString(), outcome })}\n`
        );
    };
    const wakeLater = (name: string, text: string) =>
      schedules.set(name, {
        at: now.add(wakeAfterRevert).toString(),
        internal: true,
        why: "tell the agent how its owner's revert went",
        data: { wake: text },
      });
    const current = Object.fromEntries(
      await Promise.all(
        plan.files.map(async (file) => {
          const found = await git([
            'rev-parse',
            '--verify',
            '-q',
            `${main}:${file.path}`,
          ]);
          return [
            file.path,
            found.code === 0 ? found.stdout.trim() : null,
          ] as const;
        })
      )
    );
    const moved = movedOn(plan, current);
    const name = `self-revert-${plan.change.slice(0, 8)}`;
    if (moved.length > 0) {
      await mark('revert_pending');
      await wakeLater(name, pendingWake(plan, moved));
      acted = 'pending';
      continue;
    }
    const directory = await heartbeat.scratch.make();
    const checkout = join(directory, 'revert');
    try {
      const added = await git([
        'worktree',
        'add',
        '-q',
        '-b',
        name,
        checkout,
        main,
      ]);
      if (added.code !== 0)
        throw new Error(
          `can't make the revert's worktree: ${added.stderr.trim()}`
        );
      for (const file of plan.files) {
        if (file.before === null) {
          await git(['rm', '-q', '--', file.path], { cwd: checkout });
          continue;
        }
        const text = await git(['cat-file', '-p', file.before], {
          cwd: checkout,
        });
        await disk.write(join(checkout, file.path), text.stdout);
        await git(['add', '--', file.path], { cwd: checkout });
      }
      const committed = await git(
        [
          'commit',
          '-q',
          '-m',
          `Revert: ${plan.why}\n\nSelf-Change: revert ${plan.change}\nCaused-By: owner ${plan.by}`,
        ],
        { cwd: checkout }
      );
      if (committed.code !== 0)
        throw new Error(`can't commit the revert: ${committed.stderr.trim()}`);
    } finally {
      await git(['worktree', 'remove', '--force', checkout]);
      await heartbeat.scratch.remove(directory);
    }
    // Marked, and the wake set, before landing: a restart may follow it.
    await mark('reverted');
    await wakeLater(name, revertedWake(plan));
    const landed = await land(context, {
      branch: name,
      what: `revert of a change to my own layer, as my owner asked`,
    });
    if (landed.status === 'refused')
      throw new Error(`the revert didn't land: ${landed.reason}`);
    return 'landing';
  }
  return acted;
};

export const selfModule = module({
  name: 'self',
  summary:
    'Change your own layer (principles, persona) through its gates: developCharacter, or landSelf for a branch you made.',
  file: import.meta.path,
  functions: { developCharacter, landSelf },
});

export const selfCapabilities = behavior<Needs>().capability(selfModule);
