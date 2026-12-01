/**
 * Commits whatever the agent changed, in two lanes, so its memory and
 * self-edits have history and only checked code reaches main.
 *
 * - **State** (`lanes.state`: notes, jobs, sessions) is committed straight
 *   to main, which is brought level with the remote's: fetched, the agent's
 *   commits replayed on top, then pushed. A replay that conflicts, or the
 *   live checkout's unsaved code in the way of the owner's change, leaves
 *   main's commits local: the owner hears once, a lifecycle line and a span
 *   say so every time, and the next commit tries again. Never force-pushed.
 * - **Code** (everything else) is committed to `lanes.wip` with an index of
 *   its own, so the live checkout stays on main with the code edits in its
 *   tree. A wip commit's tree is main's plus the live checkout's code; its
 *   parents are the last wip commit, and main when main has moved since, so
 *   pushing wip is always a fast-forward. Code reaches main only through
 *   land (`land.ts`).
 *
 * Off main (the owner checked something else out), everything is committed
 * to that branch, and nothing is pulled or pushed.
 */
import { lanes } from './config.ts';
import { conflicted, settled } from './guard.ts';
import { type Repository, upstreamRef } from './repository.ts';

export type CommitResult =
  /** Nothing to commit and nothing to push. */
  | 'clean'
  /** Committed, and not pushed: there is no remote, or the checkout isn't on main. */
  | 'committed'
  | 'pushed'
  /** Not committed, e.g. no identity. The change stays in the tree for the next commit. */
  | 'commit-failed'
  /** The fetch failed for a reason that isn't a conflict, e.g. the network. The next commit retries. */
  | 'pull-failed'
  /** The remote's main can't be taken in: main's commits stay local, and the next commit retries. */
  | 'rebase-conflict'
  /** The push failed, e.g. someone pushed since the fetch. The next commit fetches and retries. */
  | 'push-failed'
  /** The git lock stayed busy. The change stays in the tree for the next commit. */
  | 'locked';

/**
 * When main is synced with the remote: `always` (the tick, `bin/agent
 * commit`, land: they take in what the owner pushed), or only when there is
 * something of the agent's to push (the committer's looks: nothing changed
 * is nothing done).
 */
export type Pull = 'always' | 'when-ahead';

const noRemoteMain = /couldn't find remote ref/;
const firstLine = (text: string): string =>
  text.trim().split('\n')[0]?.slice(0, 300) ?? '';

/** The line of a push's output that says why it failed, not the `To <url>` before it. */
const pushError = (text: string): string =>
  (
    text
      .split('\n')
      .find((line) => /rejected|error|fatal|denied/i.test(line)) ??
    firstLine(text)
  )
    .trim()
    .slice(0, 300);

/** The state lane's paths, from the repository's top. */
const statePaths = lanes.state.map((path) => `:(top)${path}`);
/** The code lane's paths: everything that isn't state. */
const codePaths = [
  ':(top)',
  ...lanes.state.map((path) => `:(top,exclude)${path}`),
];

/** An index of the agent's own, in the git directory, for building commits off the live checkout. */
const ownIndex = async (
  { git }: Pick<Repository, 'git'>,
  name: string
): Promise<Readonly<Record<string, string>>> => ({
  GIT_INDEX_FILE: (
    await git(['rev-parse', '--path-format=absolute', '--git-path', name])
  ).stdout.trim(),
});

const wipIndex = 'agent-wip.index';
const landIndex = 'agent-land.index';

const revision = async (
  { git }: Pick<Repository, 'git'>,
  ref: string
): Promise<string | undefined> => {
  const parsed = await git(['rev-parse', '--verify', '-q', ref]);
  return parsed.code === 0 ? parsed.stdout.trim() : undefined;
};

const isAncestor = async (
  { git }: Pick<Repository, 'git'>,
  ancestor: string,
  of: string
): Promise<boolean> =>
  (await git(['merge-base', '--is-ancestor', ancestor, of])).code === 0;

/** Whether two commits or trees differ in code, leaving state out. */
export const codeDiffers = async (
  { git }: Pick<Repository, 'git'>,
  a: string,
  b: string
): Promise<boolean> =>
  (await git(['diff', '--quiet', a, b, '--', ...codePaths])).code !== 0;

/** Replaces the state in an index with main's. Failures are logged: wip's state is then an older main's. */
const withMainState = async (
  repository: Pick<Repository, 'git' | 'main' | 'log'>,
  env: Readonly<Record<string, string>>
): Promise<void> => {
  const { git, main } = repository;
  const removed = await git(
    // Forced: this index's state is any old main's, never the tree's.
    [
      'rm',
      '-r',
      '-q',
      '-f',
      '--cached',
      '--ignore-unmatch',
      '--',
      ...statePaths,
    ],
    { env }
  );
  if (removed.code !== 0)
    await repository.log(
      `commit: wip state not refreshed: ${firstLine(removed.stderr)}`
    );
  for (const path of lanes.state) {
    const directory = path.replace(/\/+$/, '');
    const tree = await git([
      'rev-parse',
      '--verify',
      '-q',
      `${main}:${directory}`,
    ]);
    if (tree.code !== 0) continue;
    const read = await git(
      ['read-tree', `--prefix=${directory}/`, tree.stdout.trim()],
      { env }
    );
    if (read.code !== 0)
      await repository.log(
        `commit: wip state not refreshed: ${firstLine(read.stderr)}`
      );
  }
};

/** Main's commits replayed onto the remote's, in a worktree of its own: the new SHA, `conflict`, or `failed` when it couldn't run. */
const replayOnto = async (
  repository: Repository,
  theirs: string
): Promise<string | 'conflict' | 'failed'> => {
  const { git, main } = repository;
  const where = (
    await git([
      'rev-parse',
      '--path-format=absolute',
      '--git-path',
      'agent-replay',
    ])
  ).stdout.trim();
  // One left by a process that died here is in the way.
  await git(['worktree', 'remove', '--force', where]);
  await git(['worktree', 'prune']);
  const added = await git(['worktree', 'add', '-q', '--detach', where, main]);
  if (added.code !== 0) {
    await repository.log(
      `commit: no worktree to replay in; will retry: ${firstLine(added.stderr)}`
    );
    return 'failed';
  }
  try {
    const rebased = await git(
      ['-c', 'commit.gpgsign=false', 'rebase', '-q', theirs],
      { cwd: where }
    );
    if (rebased.code === 0)
      return (await git(['rev-parse', 'HEAD'], { cwd: where })).stdout.trim();
    await git(['rebase', '--abort'], { cwd: where });
    return 'conflict';
  } finally {
    await git(['worktree', 'remove', '--force', where]);
  }
};

/** Main's commits stay local: the owner hears once, the log and a span every time. */
const stayLocal = async (
  repository: Repository,
  reason: 'rebase-conflict' | 'checkout-in-the-way',
  theirs: string,
  detail: string
): Promise<'rebase-conflict'> => {
  await repository.log(
    reason === 'rebase-conflict'
      ? `commit: pulling ${theirs.slice(0, 12)} conflicts; aborted, staying local: ${detail}`
      : `commit: the live checkout's unsaved code is in the way of ${theirs.slice(0, 12)}; staying local: ${detail}`
  );
  await repository.stayingLocal({ lane: 'state', reason, theirs });
  await conflicted(repository, theirs);
  return 'rebase-conflict';
};

/**
 * Brings local main level with the remote's: fetch, then fast-forward, or
 * replay main's commits on top of the remote's. The live checkout moves with
 * `reset --keep`, so the code edits in its tree stay, and a change of the
 * owner's to a file the agent is editing is refused rather than lost. The
 * git lock must be held, and the checkout on main.
 */
export const pullMain = async (
  repository: Repository
): Promise<'pulled' | 'pull-failed' | 'rebase-conflict'> => {
  const { git, remote, main } = repository;
  const upstream = upstreamRef(repository);
  const fetched = await git([
    'fetch',
    '-q',
    remote,
    `+refs/heads/${main}:${upstream}`,
  ]);
  // A remote with no main yet has nothing to pull: the push makes it.
  if (fetched.code !== 0 && noRemoteMain.test(fetched.stderr)) return 'pulled';
  if (fetched.code !== 0) {
    await repository.log('commit: pull failed; will retry');
    return 'pull-failed';
  }
  const theirs = (await revision(repository, upstream)) ?? '';
  const ours = (await revision(repository, `refs/heads/${main}`)) ?? '';
  if (await isAncestor(repository, theirs, ours)) {
    await settled(repository);
    return 'pulled';
  }
  let target = theirs;
  if (!(await isAncestor(repository, ours, theirs))) {
    const replayed = await replayOnto(repository, theirs);
    if (replayed === 'failed') return 'pull-failed';
    if (replayed === 'conflict')
      return stayLocal(
        repository,
        'rebase-conflict',
        theirs,
        "main's commits don't replay on the remote's"
      );
    target = replayed;
  }
  const moved = await git(['reset', '-q', '--keep', target]);
  if (moved.code !== 0)
    return stayLocal(
      repository,
      'checkout-in-the-way',
      theirs,
      firstLine(moved.stderr)
    );
  await settled(repository);
  return 'pulled';
};

/** Pushes main. The git lock must be held. */
export const pushMain = async (
  repository: Repository
): Promise<'pushed' | 'push-failed'> => {
  const pushed = await repository.git([
    'push',
    '-q',
    repository.remote,
    `HEAD:${repository.main}`,
  ]);
  if (pushed.code === 0) return 'pushed';
  await repository.log(
    `commit: push failed; will retry: ${pushError(pushed.stderr)}`
  );
  return 'push-failed';
};

/** Whether local main has commits the remote's hasn't. */
const mainAhead = async (repository: Repository): Promise<boolean> => {
  const ahead = await repository.git([
    'rev-list',
    '--count',
    `${upstreamRef(repository)}..refs/heads/${repository.main}`,
  ]);
  // No remote main yet: everything is ahead.
  if (ahead.code !== 0)
    return (await revision(repository, upstreamRef(repository))) === undefined;
  return ahead.stdout.trim() !== '0';
};

/** Fetches main and replays the agent's commits on it, then pushes what is left to push. The git lock must be held. */
export const syncMain = async (
  repository: Repository,
  local: 'clean' | 'committed'
): Promise<Exclude<CommitResult, 'locked' | 'commit-failed'>> => {
  const pulled = await pullMain(repository);
  if (pulled !== 'pulled') return pulled;
  if (!(await mainAhead(repository))) return local;
  return pushMain(repository);
};

/** The remote's wip as the last push saw it. */
const upstreamWip = ({ remote }: Pick<Repository, 'remote'>): string =>
  `refs/remotes/${remote}/${lanes.wip.replace(/^refs\/heads\//, '')}`;

/**
 * Commits the live checkout's code to wip, when it differs from the last
 * wip commit (or from main, before the first). The git lock must be held.
 */
export const saveWip = async (
  repository: Repository,
  message: string
): Promise<'saved' | 'unchanged' | 'failed'> => {
  const { git, main } = repository;
  const env = await ownIndex(repository, wipIndex);
  // A first save starts from main's tree, so what git tracks but ignores stays.
  const listed = await git(['ls-files', '-s', '--', ...codePaths], { env });
  if (listed.code === 0 && listed.stdout.trim() === '')
    await git(['read-tree', main], { env });
  await withMainState(repository, env);
  const added = await git(['add', '-A', '--', ...codePaths], { env });
  const tree = await git(['write-tree'], { env });
  if (added.code !== 0 || tree.code !== 0) {
    await repository.log(
      `commit: wip not saved: ${firstLine(added.stderr || tree.stderr)}`
    );
    return 'failed';
  }
  const saved = tree.stdout.trim();
  const local = await revision(repository, lanes.wip);
  // A new checkout of a repository that has a wip carries it on, so the
  // push stays a fast-forward and the earlier saves aren't lost.
  const previous =
    local ?? (await revision(repository, upstreamWip(repository)));
  const mainSha = (await revision(repository, main)) ?? '';
  if (!(await codeDiffers(repository, previous ?? mainSha, saved))) {
    // The remote's wip is this tree's: take it on as ours.
    if (local === undefined && previous !== undefined)
      await git(['update-ref', lanes.wip, previous, '']);
    return 'unchanged';
  }
  const parents =
    previous === undefined
      ? [mainSha]
      : (await isAncestor(repository, mainSha, previous))
        ? [previous]
        : [previous, mainSha];
  const made = await git([
    '-c',
    'commit.gpgsign=false',
    'commit-tree',
    saved,
    ...parents.flatMap((parent) => ['-p', parent]),
    '-m',
    message,
  ]);
  if (made.code !== 0) {
    await repository.log(`commit: wip not saved: ${firstLine(made.stderr)}`);
    return 'failed';
  }
  // Moves wip only from where it was read: nothing else writes it.
  const moved = await git([
    'update-ref',
    lanes.wip,
    made.stdout.trim(),
    local ?? '',
  ]);
  if (moved.code !== 0) {
    await repository.log(`commit: wip not saved: ${firstLine(moved.stderr)}`);
    return 'failed';
  }
  return 'saved';
};

/** Pushes wip when the remote's is behind; always a fast-forward. The git lock must be held. */
const pushWip = async (
  repository: Repository
): Promise<'pushed' | 'clean' | 'push-failed'> => {
  const ours = await revision(repository, lanes.wip);
  if (ours === undefined) return 'clean';
  if ((await revision(repository, upstreamWip(repository))) === ours)
    return 'clean';
  const pushed = await repository.git([
    'push',
    '-q',
    repository.remote,
    `${lanes.wip}:${lanes.wip}`,
  ]);
  if (pushed.code === 0) return 'pushed';
  await repository.log(
    `commit: wip push failed; will retry: ${pushError(pushed.stderr)}`
  );
  return 'push-failed';
};

/**
 * What a land of wip lands: main's tree with wip's code, or undefined when
 * wip's code is main's already. The git lock must be held.
 */
export const wipTree = async (
  repository: Repository
): Promise<string | undefined> => {
  const { git, main } = repository;
  const wip = await revision(repository, lanes.wip);
  if (wip === undefined || !(await codeDiffers(repository, main, wip)))
    return undefined;
  const env = await ownIndex(repository, landIndex);
  await git(['read-tree', wip], { env });
  await withMainState(repository, env);
  const tree = await git(['write-tree'], { env });
  return tree.code === 0 ? tree.stdout.trim() : undefined;
};

/** Off main: everything to the branch that is out, as before there were lanes. */
const commitAll = async (
  repository: Repository,
  message: string
): Promise<'clean' | 'committed' | 'commit-failed'> => {
  const { git } = repository;
  await git(['add', '-A']);
  if ((await git(['diff', '--cached', '--quiet'])).code === 0) return 'clean';
  const committed = await git([
    '-c',
    'commit.gpgsign=false',
    'commit',
    '-qm',
    message,
  ]);
  if (committed.code === 0) return 'committed';
  await repository.log(`commit: not committed: ${firstLine(committed.stderr)}`);
  return 'commit-failed';
};

/** The state lane: state to main. */
const commitState = async (
  repository: Repository,
  message: string
): Promise<'clean' | 'committed' | 'commit-failed'> => {
  const { git } = repository;
  // One root at a time: a root with nothing in it (no jobs yet) is nothing
  // to add, and must not stop the others.
  for (const path of statePaths) {
    const added = await git(['add', '-A', '--', path]);
    if (added.code !== 0 && !/did not match any files/.test(added.stderr)) {
      await repository.log(
        `commit: state not added: ${firstLine(added.stderr)}`
      );
      return 'commit-failed';
    }
  }
  // The roots with something staged: a commit's pathspec must match.
  const staged: string[] = [];
  for (const path of statePaths)
    if ((await git(['diff', '--cached', '--quiet', '--', path])).code !== 0)
      staged.push(path);
  if (staged.length === 0) return 'clean';
  // Only state: anything else staged stays out of main.
  const committed = await git([
    '-c',
    'commit.gpgsign=false',
    'commit',
    '-q',
    '-m',
    message,
    '--',
    ...staged,
  ]);
  if (committed.code === 0) return 'committed';
  // No identity lands here. It stays staged for the next run.
  await repository.log(`commit: not committed: ${firstLine(committed.stderr)}`);
  return 'commit-failed';
};

/** Both lanes, then main and wip level with the remote. The git lock must be held. */
export const commitLocked = async (
  repository: Repository,
  message: string,
  pull: Pull = 'always'
): Promise<Exclude<CommitResult, 'locked'>> => {
  const { git } = repository;
  const head = (await git(['symbolic-ref', '--short', '-q', 'HEAD'])).stdout;
  // Only main is synced from here; a branch comes in through land.
  if (head.trim() !== repository.main) return commitAll(repository, message);

  const state = await commitState(repository, message);
  if (state === 'commit-failed') return state;
  const remote = await repository.hasRemote();
  // Main first: what it takes in from the remote is in the tree, and so in
  // the wip saved next, and in what a land of wip lands.
  const synced =
    remote && (pull === 'always' || (await mainAhead(repository)))
      ? await syncMain(repository, state)
      : state;
  const wip = await saveWip(repository, message);
  if (wip === 'failed') return 'commit-failed';
  if (!remote)
    return synced === 'committed' || wip === 'saved' ? 'committed' : 'clean';
  const pushedWip = await pushWip(repository);
  if (synced !== 'clean' && synced !== 'committed' && synced !== 'pushed')
    return synced;
  if (pushedWip === 'push-failed') return pushedWip;
  return pushedWip === 'pushed' ? 'pushed' : synced;
};

/**
 * Whether there is anything to save: state changed, main or wip ahead of
 * the remote's, or code changed since wip was last saved. Read without the
 * lock: the commit that follows takes it, and finds out again. A stat-only
 * change can look like one; the commit then finds nothing.
 */
export const unsaved = async (repository: Repository): Promise<boolean> => {
  // Never the index's lock: a commit holding it must not fail for a look.
  const git: Repository['git'] = (args, options = {}) =>
    repository.git(args, {
      ...options,
      env: { ...options.env, GIT_OPTIONAL_LOCKS: '0' },
    });
  const head = (await git(['symbolic-ref', '--short', '-q', 'HEAD'])).stdout;
  if (head.trim() !== repository.main)
    return (await git(['status', '--porcelain'])).stdout.trim() !== '';
  const state = await git(['status', '--porcelain', '--', ...statePaths]);
  if (state.code === 0 && state.stdout.trim() !== '') return true;
  const env = await ownIndex(repository, wipIndex);
  if (
    (await git(['diff-files', '--quiet', '--', ...codePaths], { env })).code !==
    0
  )
    return true;
  const untracked = await git(
    ['ls-files', '--others', '--exclude-standard', '--', ...codePaths],
    { env }
  );
  if (untracked.stdout.trim() !== '') return true;
  if (!(await repository.hasRemote())) return false;
  if (await mainAhead(repository)) return true;
  const wip = await revision(repository, lanes.wip);
  return (
    wip !== undefined &&
    (await revision(repository, upstreamWip(repository))) !== wip
  );
};

export const commit = async (
  repository: Repository,
  message: string,
  waitMs: number,
  pull: Pull = 'always'
): Promise<CommitResult> => {
  const held = await repository.hold(waitMs);
  if (held === undefined) return 'locked';
  try {
    return await commitLocked(repository, message, pull);
  } finally {
    held.release();
  }
};

const quoted = /^"|"$/g;
const renamed = /^.* -> /;
const shown = 5;
const baseName = (path: string): string =>
  path.replace(/\/+$/, '').split('/').at(-1) ?? path;

/** "self-edit: a.md,b.ts (session in <folder>)" from `git status --porcelain`. */
export const selfEditMessage = (porcelain: string, cwd = '?'): string => {
  const names = porcelain
    .split('\n')
    .filter((line) => line !== '')
    .map((line) =>
      baseName(line.slice(3).replace(renamed, '').replace(quoted, ''))
    );
  const files = [...new Set(names)].sort().slice(0, shown).join(',');
  return `self-edit: ${files || 'push'} (session in ${baseName(cwd)})`;
};

/** A Claude Code hook's input, as far as the self-commit hook reads it. */
export type HookInput = {
  readonly hook_event_name?: string | undefined;
  readonly cwd?: string | undefined;
  readonly tool_input?:
    | {
        readonly file_path?: string | undefined;
        readonly notebook_path?: string | undefined;
      }
    | undefined;
};

/** A PostToolUse for a file outside the repository is none of our business. Anything else (a Stop) is. */
export const concerns = (input: HookInput, root: string): boolean => {
  if (input.hook_event_name !== 'PostToolUse') return true;
  const file =
    input.tool_input?.file_path ?? input.tool_input?.notebook_path ?? '';
  return file.startsWith(`${root}/`);
};

/** The commit message after a wake, from the event that led to it. */
export const wakeMessage = ({
  source,
  schedule,
  tick,
  reason,
  ok,
}: {
  /** The event's source, e.g. `conversations` or `schedules`. */
  readonly source: string;
  /** The schedule's name, if the event was a firing. */
  readonly schedule: string | undefined;
  /** The name of the heartbeat's own schedule, and why its last tick woke. */
  readonly tick: string;
  readonly reason: string | undefined;
  readonly ok: boolean;
}): string => {
  const status = ok ? 'ok' : 'failed';
  if (schedule === undefined) return `${source}: ${status}`;
  if (schedule !== tick) return `${schedule}: ${status}`;
  return `${tick}: ${status}${reason === undefined ? '' : ` (${reason})`}`;
};
