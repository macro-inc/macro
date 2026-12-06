/**
 * The heartbeat's real adapters, built from the context: git and gh run as
 * the agent, and the pieces a tick is made of. Everything here is thin; what
 * it feeds is decided in the files it imports.
 */
import type { Woke } from '@macro-inc/muppet/core/agent';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { readJson, writeJson } from '../../context/disk.ts';
import { githubToken } from '../../context/identity.ts';
import { output } from '../../context/shell.ts';
import { state } from '../../context/state.ts';
import type { People } from '../../contracts.ts';
import type { Chat } from '../chat/macro.ts';
import type { JobStore } from '../jobs/store.ts';
import { recordTests, testsFile, workLogRow } from '../jobs/tests.ts';
import {
  owner as patchesOwner,
  statusFile as patchesStatusFile,
  patchesTool,
} from '../patches/config.ts';
import { BootPatches } from '../patches/records.ts';
import { workLogPorts } from '../work-log/context.ts';
import { writeWorkLog } from '../work-log/wire.ts';
import {
  type RepositoryState,
  repositoryHeading,
  type Sources,
  snapshot,
} from './collect.ts';
import { type CommitResult, commit } from './commit.ts';
import type { Committer } from './committer.ts';
import { limits, logs, restartLimits, settings } from './config.ts';
import type { HeartbeatContext } from './context.ts';
import {
  armIfPending,
  type PassPorts,
  type RestartPorts,
  RestartRecord,
  restartOnHeadMove,
  restartPending,
} from './idle-restart.ts';
import {
  type CheckRun,
  ciVerdict,
  type LandDeps,
  worktreeCheck,
} from './land.ts';
import { stuckRequest, tickRequest } from './prompt.ts';
import { prune, type Rule } from './prune.ts';
import { githubRepo, type Repository } from './repository.ts';
import {
  restartCheck,
  restartCheckSchedule,
  watchedFile,
} from './schedules.ts';
import { type Misplaced, misplaced } from './state.ts';
import {
  commitFindings,
  type Finding,
  jobFindings,
  scheduleFindings,
  watchFindings,
} from './stuck.ts';
import {
  type Beat,
  type Checked,
  Cursor,
  mentionedIds,
  type Stale,
} from './tick.ts';

/** What the repository's adapters need: the heartbeat's context, the scheduler and Macro (from chat). */
export type RepositoryNeeds = HeartbeatContext & {
  readonly schedules: Schedules;
  readonly chat: Pick<Chat, 'dm'>;
  readonly people?: People;
};

/** What the heartbeat needs from the rest of the agent: the above, the job runner's jobs, and the library's committer. */
export type Needs = RepositoryNeeds & {
  readonly jobs: Pick<JobStore, 'list'>;
  readonly commits: Pick<Committer, 'failingSince'>;
};

/** Chat's history of each channel: its owner and directory, as chat's context names them. */
const chatOwner = 'chat';
const chatHistory = 'history';

/** Runs a program as the agent and returns its exit, never throwing on a failure. */
const asAgent =
  ({ shell, environment }: Pick<Needs, 'shell' | 'environment'>) =>
  async (
    argv: readonly string[],
    options: { readonly cwd?: string; readonly timeoutMs?: number } = {}
  ) =>
    shell.run(argv, { ...options, env: await environment() });

/**
 * A land's checkout gets its own patches laid over the packages this boot
 * runs on, as its boot would, so the check runs the candidate patch: why
 * one doesn't apply, or undefined. A boot whose launcher lays no patches
 * has no status, and the check runs on the live checkout's packages.
 */
const layPatches = async (
  context: Pick<Needs, 'shell' | 'environment' | 'disk' | 'join' | 'state'>,
  checkout: string
): Promise<string | undefined> => {
  const status = (root: string) =>
    context.join(
      state({ root, join: context.join }).run(patchesOwner),
      patchesStatusFile
    );
  const booted = await readJson(
    context.disk,
    context.join(context.state.run(patchesOwner), patchesStatusFile),
    BootPatches
  );
  if (booted === undefined) return undefined;
  const laid = await asAgent(context)(
    [
      settings.bun,
      patchesTool,
      '--workspace',
      checkout,
      '--modules',
      booted.modules,
    ],
    { timeoutMs: limits.patches }
  );
  if (laid.code !== 0)
    return `its patches couldn't be laid: ${laid.stderr.trim().slice(0, 300)}`;
  const candidate = await readJson(context.disk, status(checkout), BootPatches);
  if (candidate === undefined) return "its patches' status wasn't written";
  if (candidate.problem !== undefined) return candidate.problem;
  const broken = candidate.patches.filter(
    ({ status }) => status === 'failed' || status === 'refused'
  );
  return broken.length === 0
    ? undefined
    : `its patches don't all apply: ${broken
        .map(
          ({ package: name, status, reason }) =>
            `${name} ${status}${reason === undefined ? '' : ` (${reason})`}`
        )
        .join('; ')}`;
};

/** Whether the agent can reach GitHub as itself. */
const hasGithub = ({ credentials }: Pick<Needs, 'credentials'>) =>
  credentials.has(githubToken);

/** Thrown by what can't work without GitHub, naming what to add. */
export const needsGithub = (what: string): Error =>
  new Error(
    `${what} needs GitHub: ask your owner to add the ${githubToken} credential (a token for your GitHub account) to your credentials; you can't store one yourself.`
  );

export const repositoryOf = (context: RepositoryNeeds): Repository => {
  const { config, heartbeat, disk, clock, log, chat } = context;
  // Commits are the agent's own whether or not it has a GitHub account: its
  // name and email come from its settings. The remote authenticates through
  // the credential helper its launcher set up, pinned on git's command line
  // with the rest of what git trusts, and only in the agent's own process
  // (`heartbeat.git`, `agentGit`).
  const git = heartbeat.git;
  return {
    git,
    remote: settings.remote,
    main: settings.main,
    hasRemote: async () =>
      (await git(['remote', 'get-url', '--push', settings.remote])).code === 0,
    dm: async (text) => {
      await chat.dm(config.owner, text);
    },
    marker: {
      read: async () =>
        (await disk.read(heartbeat.paths.conflict))?.trim() || undefined,
      write: (sha) => disk.write(heartbeat.paths.conflict, `${sha}\n`),
      clear: () => disk.remove(heartbeat.paths.conflict),
    },
    hold: (waitMs) => heartbeat.lock(heartbeat.paths.gitLock, waitMs),
    clock,
    log: (line) => log.event(logs.heartbeat, { line }),
    trace: context.trace,
  };
};

/** What is wrong with the agent's repository: a pull that conflicts, and files git keeps that it shouldn't. */
export const repositoryStateOf = async (
  context: Needs
): Promise<RepositoryState> => ({
  conflict: await repositoryOf(context).marker.read(),
  misplaced: await misplacedNow(context),
});

/** Which files under the state directory git tracks that their bucket says it shouldn't. */
export const misplacedNow = async (context: Needs): Promise<Misplaced> => {
  // No state directory yet: nothing is recorded, so nothing is tracked.
  if (!(await context.disk.exists(context.heartbeat.stateRoot)))
    return { local: [], stray: [] };
  const tracked = await repositoryOf(context).git(['ls-files'], {
    cwd: context.heartbeat.stateRoot,
  });
  if (tracked.code !== 0)
    throw new Error(
      `can't list tracked state: ${tracked.stderr.trim().slice(0, 300)}`
    );
  return misplaced(tracked.stdout.split('\n').filter((path) => path !== ''));
};

/** The snapshot's real sources. */
export const sourcesOf = (context: Needs): Sources => ({
  repository: () => repositoryStateOf(context),
  sections: () =>
    Promise.all(context.heartbeat.sections.map((section) => section())),
});

export const collectNow = (context: Needs): Promise<string> =>
  snapshot(sourcesOf(context));

/** Every rule that keeps the agent's files bounded: its logs, chat's histories, and what other areas added. */
export const pruneRules = async ({
  config,
  state,
  join,
  heartbeat,
}: Needs): Promise<readonly Rule[]> => [
  ...(await heartbeat.tree.entries(heartbeat.buckets.log))
    .filter(({ directory }) => directory)
    .map(
      ({ name }): Rule => ({
        kind: 'logs',
        directory: join(heartbeat.buckets.log, name),
        days: config.keep.logDays,
        lines: config.keep.logLines,
      })
    ),
  {
    kind: 'trim',
    directory: join(state.private(chatOwner), chatHistory),
    lines: config.keep.historyLines,
  },
  ...heartbeat.prune,
];

export const pruneNow = async (context: Needs) =>
  prune({
    rules: await pruneRules(context),
    tree: context.heartbeat.tree,
    disk: context.disk,
    join: context.join,
    now: context.clock.now(),
  });

const CheckRuns = z.array(
  z.object({
    name: z.string(),
    status: z.string(),
    conclusion: z.string().nullable(),
    head_sha: z.string(),
    app: z.string().nullable(),
  })
);

const PrList = z.array(
  z.object({ number: z.number(), title: z.string(), baseRefName: z.string() })
);

/**
 * The GitHub repository a landing goes through, or undefined for the
 * repository's own check. Only a self-hosted agent with its own GitHub token
 * and a GitHub remote lands through a PR and CI; a hosted agent (its remote is
 * Macro's agent git server, and it has no token) never does.
 */
export const githubLanding = ({
  token,
  pushUrl,
}: {
  readonly token: boolean;
  readonly pushUrl: string | undefined;
}): string | undefined =>
  token && pushUrl !== undefined ? githubRepo(pushUrl) : undefined;

/** The restart file, under its lock (`idle-restart.ts`), in any of the agent's processes. */
export const restartPortsOf = ({
  heartbeat,
  disk,
  clock,
  schedules,
}: Pick<
  Needs,
  'heartbeat' | 'disk' | 'clock' | 'schedules'
>): RestartPorts => ({
  locked: async (act) => {
    // A holder stuck past the wait must not cost a landing its restart.
    const held = await heartbeat.lock(
      heartbeat.paths.restartLock,
      limits.restartLockWait
    );
    try {
      return await act();
    } finally {
      held?.release();
    }
  },
  read: () => readJson(disk, heartbeat.paths.restart, RestartRecord),
  write: (record) => writeJson(disk, heartbeat.paths.restart, record),
  now: () => clock.now(),
  arm: async () => {
    const set = await schedules.set(restartCheck, restartCheckSchedule);
    if (set.kind === 'invalid') throw new Error(set.error);
  },
});

/**
 * The heartbeat's commit, as the agent's process makes it: then, still
 * under the git lock, a restart is recorded as pending when HEAD moved off
 * the behavior this process booted on (`restartOnHeadMove`). Elsewhere, or
 * where nothing supervises the agent, just the commit.
 */
export const commitOf =
  (context: RepositoryNeeds) =>
  async (message: string): Promise<CommitResult> => {
    const repository = repositoryOf(context);
    const booted = await context.heartbeat.booted;
    if (booted === undefined)
      return commit(repository, message, limits.commitLockWait);
    const ports = restartPortsOf(context);
    return commit(repository, message, limits.commitLockWait, () =>
      restartOnHeadMove(repository, {
        booted,
        read: ports.read,
        record: restartPending(ports),
      })
    );
  };

/** At a boot, the one-minute check again if a restart is still pending. */
export const armRestartIfPending = (
  context: Pick<Needs, 'heartbeat' | 'disk' | 'clock' | 'schedules'>
): Promise<boolean> => armIfPending(restartPortsOf(context));

/** What the agent's process checks a pending restart with, or undefined when nothing supervises it. */
export const restartPassOf = (
  context: Pick<Needs, 'heartbeat' | 'disk' | 'clock' | 'log' | 'schedules'>
): PassPorts | undefined => {
  const { heartbeat, log } = context;
  const { restart } = heartbeat;
  if (restart === undefined) return undefined;
  return {
    ...restartPortsOf(context),
    startedAt: heartbeat.startedAt,
    busy: heartbeat.busy,
    restart,
    disarm: async () => {
      await context.schedules.remove(restartCheck);
    },
    onHead: async (sha) =>
      (await heartbeat.git(['merge-base', '--is-ancestor', sha, 'HEAD']))
        .code === 0,
    limits: restartLimits,
    log: (entry) => log.event(logs.heartbeat, entry),
  };
};

/** What a landing needs, for the repository as it is now: the repository's own check, or GitHub's PR and CI with a GitHub remote and the agent's token. */
export const landDepsOf = async (
  context: Needs,
  repository: Repository
): Promise<LandDeps> => {
  const { heartbeat, disk, log, shell, clock } = context;
  const run = asAgent(context);
  const tokened = await hasGithub(context);
  const url =
    tokened && (await repository.hasRemote())
      ? await repository.git(['remote', 'get-url', '--push', settings.remote])
      : undefined;
  const repo = githubLanding({
    token: tokened,
    pushUrl: url?.code === 0 ? url.stdout : undefined,
  });
  const gh = async (args: readonly string[]): Promise<unknown> =>
    JSON.parse(
      await output(shell, [settings.gh, ...args], {
        env: await context.environment(),
        timeoutMs: limits.gh,
      })
    );
  const localCheck = worktreeCheck({
    repository,
    checkouts: heartbeat.scratch,
    run: (argv, { cwd }) => run(argv, { cwd, timeoutMs: limits.ciTimeout }),
    check: [settings.bun, 'run', settings.checkScript],
    prepare: (checkout) => layPatches(context, checkout),
    failed: (sha, text) =>
      log.event(logs.heartbeat, {
        line: `land: the check failed on ${sha.slice(0, 12)}`,
        output: text.trim().slice(-2000),
      }),
    now: () => isoText(clock.now()),
    trace: context.trace,
    tested: async (line) => {
      await recordTests(
        disk,
        testsFile(context.state.jobs, context.join, line.at),
        line
      );
      await log.event('tests', line);
      // A failed write is logged in the work-log stream; the land goes on.
      await writeWorkLog(workLogPorts(context), workLogRow(line), undefined);
    },
  });
  return {
    github:
      repo === undefined
        ? undefined
        : {
            repo,
            pr: async (branch) =>
              PrList.parse(
                await gh([
                  'pr',
                  'list',
                  '-R',
                  repo,
                  '--head',
                  branch,
                  '--state',
                  'open',
                  '--json',
                  'number,title,baseRefName',
                ])
              )[0],
            merged: async (number) =>
              z
                .object({ state: z.string() })
                .parse(
                  await gh([
                    'pr',
                    'view',
                    String(number),
                    '-R',
                    repo,
                    '--json',
                    'state',
                  ])
                ).state === 'MERGED',
          },
    ci:
      repo === undefined
        ? localCheck
        : // A blip reading CI is "not yet": the deadline decides.
          async (sha) =>
            ciVerdict(
              await gh([
                'api',
                `repos/${repo}/commits/${sha}/check-runs?per_page=100`,
                '--jq',
                '[.check_runs[] | {name, status, conclusion, head_sha, app: .app.slug}]',
              ])
                .then((runs): readonly CheckRun[] => CheckRuns.parse(runs))
                .catch((): readonly CheckRun[] => []),
              sha,
              settings.checkJob
            ),
    scratch: heartbeat.scratch,
    appendMerge: (row) => disk.append(heartbeat.paths.merges, `${row}\n`),
    restartPending:
      heartbeat.restart === undefined
        ? undefined
        : restartPending(restartPortsOf(context)),
    pollMs: limits.ciPoll,
    ciTimeoutMs: limits.ciTimeout,
    lockWaitMs: limits.landLockWait,
    mergedPollMs: limits.mergedPoll,
    mergedTimeoutMs: limits.mergedTimeout,
  };
};

/** A merged PR's title and when it merged, from GitHub. */
export const mergedPr = async (
  context: Needs,
  repo: string,
  number: number
): Promise<{ readonly title: string; readonly mergedAt: string | null }> => {
  if (!(await hasGithub(context))) throw needsGithub('Reading a merged PR');
  return z
    .object({ title: z.string(), mergedAt: z.string().nullable() })
    .parse(
      JSON.parse(
        await output(
          context.shell,
          [
            settings.gh,
            'pr',
            'view',
            String(number),
            '-R',
            repo,
            '--json',
            'title,mergedAt',
          ],
          { env: await context.environment(), timeoutMs: limits.gh }
        )
      )
    );
};

const FirstSeen = z.record(z.string(), z.string());

/**
 * When the oldest commit the remote's main doesn't have was made, if there
 * is one. Throws when git can't say: the tick logs it, and the rest of the
 * snapshot goes on.
 */
const oldestUnpushed = async (
  repository: Repository
): Promise<Temporal.Instant | undefined> => {
  if (!(await repository.hasRemote())) return undefined;
  const range = `${repository.remote}/${repository.main}..${repository.main}`;
  const log = await repository.git(['log', '--format=%cI', range]);
  if (log.code !== 0)
    throw new Error(
      `git log ${range} failed: ${log.stderr.trim().slice(0, 300)}`
    );
  const oldest = log.stdout.trim().split('\n').at(-1) ?? '';
  return oldest === '' ? undefined : Temporal.Instant.from(oldest);
};

/**
 * What may be stuck now, whatever its age (`stuck.ts` keeps what is old
 * enough). Watches have no start time of their own: the first tick that
 * sees one records it.
 */
export const stuckNow = async (context: Needs): Promise<readonly Finding[]> => {
  const { clock, disk, heartbeat, schedules, jobs, commits } = context;
  const now = clock.now();
  const statuses = await schedules.list();
  const watches = statuses.flatMap(({ name, schedule }) => {
    const file = watchedFile(schedule.data);
    return file === undefined ? [] : [{ name, file }];
  });
  const seen = (await readJson(disk, heartbeat.paths.watches, FirstSeen)) ?? {};
  // By name and file: a watch replaced under its name starts again.
  const keyOf = ({
    name,
    file,
  }: {
    readonly name: string;
    readonly file: string;
  }) => `${name}\n${file}`;
  const firstSeen = Object.fromEntries(
    watches.map((watch) => [keyOf(watch), seen[keyOf(watch)] ?? now.toString()])
  );
  if (JSON.stringify(firstSeen) !== JSON.stringify(seen))
    await writeJson(disk, heartbeat.paths.watches, firstSeen);
  return [
    ...(jobs === undefined
      ? []
      : jobFindings((await jobs.list()).digests, now)),
    ...scheduleFindings(statuses),
    ...commitFindings({
      oldestUnpushed: await oldestUnpushed(repositoryOf(context)),
      failingSince: commits.failingSince(),
    }),
    ...watchFindings(
      watches,
      Object.fromEntries(
        watches.flatMap((watch) => {
          const at = firstSeen[keyOf(watch)];
          return at === undefined ? [] : [[watch.name, at]];
        })
      )
    ),
  ];
};

/** The standing request of a tick, with this agent's paths in it. */
export const requestOf =
  ({ heartbeat }: Needs) =>
  (snapshot: string): string =>
    tickRequest({
      notes: heartbeat.paths.notes,
      // The repository section, when there is one, comes first.
      repository: snapshot.startsWith(repositoryHeading),
    });

/** Everything one tick touches, for the agent that is running. */
export const beatOf = (
  context: Needs,
  wake: (prompt: string) => Promise<Woke>,
  check: (prompt: string, stale: Stale) => Promise<Checked>
): Beat => {
  const { config, heartbeat, disk, clock, log, people } = context;
  return {
    now: clock.now,
    digest: heartbeat.digest,
    commit: commitOf(context),
    collect: () => collectNow(context),
    cursor: {
      read: () => readJson(disk, heartbeat.paths.cursor, Cursor),
      write: (cursor) => writeJson(disk, heartbeat.paths.cursor, cursor),
    },
    last: {
      read: () => disk.read(heartbeat.paths.snapshot),
      write: (text) => disk.write(heartbeat.paths.snapshot, text),
    },
    prune: () => pruneNow(context),
    people: async (text) =>
      (await people?.cards(mentionedIds(text, config.owner), 'reply')) ?? '',
    request: requestOf(context),
    stuck: () => stuckNow(context),
    stuckRequest: () => stuckRequest({ notes: heartbeat.paths.notes }),
    wake,
    check,
    log: (entry) => log.event(logs.heartbeat, entry),
  };
};
