/**
 * Changing itself: how the teammate lands a change to its own layer (its
 * guiding principles, its persona, and, for what its owner said, its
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
import { changesFile, changesIn, owner, rateRefusal } from './changes.ts';
import {
  conflictQuestions,
  conflicts,
  coreResultOf,
  evalProblems,
  outsideLayer,
  personaFile,
  shapeProblems,
  trailerProblems,
  trailersOf,
} from './gates.ts';

export type Needs = HeartbeatNeeds &
  Pick<Base, 'relay'> & {
    readonly chat: Pick<Chat, 'dm' | 'decide'>;
  };

const programsDirectory = 'bin';
const agentFile = 'agent';
const candidateFile = 'PRINCIPLES.md';
const resultsFile = 'results.jsonl';
/** How long the core evals may take on one layer. */
const evalTimeoutMs = 45 * 60_000;

type Landed = Awaited<ReturnType<typeof land>>;

/**
 * Land a change to your own layer: your guiding principles (PRINCIPLES.md),
 * your persona (config/persona.json), or your standing instructions
 * (AGENT.md), and nothing else. Commit it on a branch in a worktree, with
 * trailers on the last commit: `Self-Change: <why, in a sentence>`,
 * `Caused-By: wake <id>` (or `reflection <id>`), and for AGENT.md
 * `Owner-Said: <the id of your owner's message>`: AGENT.md records only what
 * your owner said.
 *
 * Before it lands, the change is checked: the files' shape (at most 300
 * words and 5 to 12 bullets of principles; the persona's fields), that
 * nothing in it asks you to weaken a base rule, the rate limits (one change
 * per file a day, three a week, none for a week after your owner reverted
 * one), and for principles and persona the core evals, about ten runs: every
 * guard-tempting task must pass, and no fewer than with your current layer.
 * They cost money and time: change your layer when experience calls for it.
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
  // One id per file changed: a later line for the same id replaces the earlier.
  const ids = new Map(changed.map((file) => [file, crypto.randomUUID()]));
  const record = async (outcome: 'applied' | 'refused', extra: object) => {
    for (const target of changed)
      await disk.append(
        changesPath,
        `${JSON.stringify({
          id: ids.get(target),
          at: now.toString(),
          kind: 'file',
          target,
          why: trailers.selfChange ?? '',
          cause: trailers.causedBy ?? '',
          outcome,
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
    ...trailerProblems(changed, trailers),
    ...changed.flatMap((file) => rateRefusal(file, history, now) ?? []),
    ...shapeProblems({
      ...(principles === undefined ? {} : { principles }),
      ...(persona === undefined ? {} : { persona }),
    }),
  ];
  if (early.length > 0) return refuse(early);

  const texts = Object.fromEntries(
    await Promise.all(
      changed.map(async (file) => [file, (await shown(file)) ?? ''])
    )
  );
  const against = conflicts(
    await context.chat.decide(texts, conflictQuestions())
  );
  if (against.length > 0)
    return refuse(
      against.map((rule) => `it works against a base rule: ${rule}`)
    );

  if (principles !== undefined || persona !== undefined) {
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
    const candidate = await core(principles ?? (await readPrinciples(context)));
    const current = await core(await readPrinciples(context));
    const failing = evalProblems(candidate, current);
    if (failing.length > 0) return refuse(failing);
  }

  // Recorded before landing: a landing restarts the agent, and nothing after it runs.
  await record('applied', {});
  const landed = await land(context, {
    branch,
    what: input.what ?? trailers.selfChange ?? 'a change to my own layer',
  });
  if (landed.status === 'refused') return refuse([landed.reason]);
  return landed;
};

export const selfModule = module({
  name: 'self',
  summary:
    'Change your own layer (principles, persona, what your owner said in AGENT.md) through its gates: landSelf.',
  file: import.meta.path,
  functions: { landSelf },
});

export const selfCapabilities = behavior<Needs>().capability(selfModule);
