/**
 * The library's commits: only the paths the library writes
 * (`libraryPaths`: jobs, digests, each area's own records), never the
 * agent's own work, which the agent commits with git's `commit`. Then main
 * is brought level with the remote's: fetched, fast-forwarded or its
 * commits replayed on top in a worktree of their own, and the live
 * checkout moved with `reset --keep`, so the agent's uncommitted changes
 * stay where they are; then pushed. Never forced, never stashed.
 *
 * A replay that conflicts, or the owner's change to a file the agent has
 * uncommitted changes in, leaves main's commits local: the owner hears
 * once, and the next commit tries again.
 */
import { libraryPaths } from './config.ts';
import { conflicted, settled } from './guard.ts';
import { type Repository, upstreamRef } from './repository.ts';

export type CommitResult =
  /** Nothing to commit and nothing to push. */
  | 'clean'
  /** Committed, and not pushed: there is no remote, or the checkout isn't on main. */
  | 'committed'
  | 'pushed'
  /** Not committed, e.g. no identity. The change stays staged for the next commit. */
  | 'commit-failed'
  /** The fetch failed for a reason that isn't a conflict, e.g. the network. The next commit retries. */
  | 'pull-failed'
  /** The remote's main and the agent's commits conflict. Commits stay local, and the next commit retries. */
  | 'rebase-conflict'
  /** The owner's change touches a file with uncommitted changes in the live checkout. Commits stay local until those are committed. */
  | 'checkout-in-the-way'
  /** The push failed, e.g. someone pushed since the fetch. The next commit fetches and retries. */
  | 'push-failed'
  /** The git lock stayed busy. The change stays in the tree for the next commit. */
  | 'locked';

const noRemoteMain = /couldn't find remote ref/;
/** The first line of git's output, cut short for a log line or a result. */
export const firstLine = (text: string): string =>
  text.trim().split('\n')[0]?.slice(0, 300) ?? '';

/** The library's paths, as pathspecs from the repository's top, the agent's own left out. */
export const libraryPathspecs: readonly string[] = [
  ...libraryPaths.owned.map((path) => `:(top)${path}`),
  ...libraryPaths.agents.map((path) => `:(top,exclude)${path}`),
];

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

/**
 * Brings local main level with the remote's: fetch, then fast-forward, or
 * replay main's commits on the remote's. The live checkout moves with
 * `reset --keep`: uncommitted changes stay, and an owner's change to a file
 * that has some is refused rather than lost. The git lock must be held, and
 * the checkout on main.
 */
export const pullMain = async (
  repository: Repository
): Promise<
  'pulled' | 'pull-failed' | 'rebase-conflict' | 'checkout-in-the-way'
> => {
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
    if (replayed === 'conflict') {
      await repository.log(
        `commit: pulling ${theirs.slice(0, 12)} conflicts; aborted, staying local`
      );
      await conflicted(repository, theirs);
      return 'rebase-conflict';
    }
    target = replayed;
  }
  const moved = await git(['reset', '-q', '--keep', target]);
  if (moved.code !== 0) {
    await repository.log(
      `commit: ${theirs.slice(0, 12)} changes a file with uncommitted changes; staying local until they are committed: ${firstLine(moved.stderr)}`
    );
    await conflicted(repository, theirs, 'uncommitted');
    return 'checkout-in-the-way';
  }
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
  const why =
    pushed.stderr
      .split('\n')
      .find((line) => /rejected|error|fatal|denied/i.test(line))
      ?.trim()
      .slice(0, 300) ?? firstLine(pushed.stderr);
  await repository.log(`commit: push failed; will retry: ${why}`);
  return 'push-failed';
};

/** Fetches main and replays the agent's commits on it, then pushes what is left to push. The git lock must be held. */
export const syncMain = async (
  repository: Repository,
  local: 'clean' | 'committed'
): Promise<Exclude<CommitResult, 'locked' | 'commit-failed'>> => {
  const pulled = await pullMain(repository);
  if (pulled !== 'pulled') return pulled;
  const ahead = await repository.git([
    'rev-list',
    '--count',
    `${upstreamRef(repository)}..HEAD`,
  ]);
  if (ahead.code === 0 && ahead.stdout.trim() === '0') return local;
  return pushMain(repository);
};

/**
 * Commits the library's paths, and only those: anything else staged or
 * changed in the tree is left as it is. The git lock must be held.
 */
export const commitLibrary = async (
  repository: Repository,
  message: string
): Promise<'clean' | 'committed' | 'commit-failed'> => {
  const { git } = repository;
  // One path at a time: one the library hasn't written yet (no jobs), or
  // one git ignores, is nothing to add, and must not stop the others.
  for (const path of libraryPaths.owned) {
    const added = await git([
      'add',
      '-A',
      '--',
      `:(top)${path}`,
      ...libraryPaths.agents.map((agents) => `:(top,exclude)${agents}`),
    ]);
    if (
      added.code !== 0 &&
      !/did not match any files|are ignored by one of your/.test(added.stderr)
    ) {
      await repository.log(`commit: not added: ${firstLine(added.stderr)}`);
      return 'commit-failed';
    }
  }
  const staged = (
    await git([
      'diff',
      '--cached',
      '--name-only',
      '-z',
      '--',
      ...libraryPathspecs,
    ])
  ).stdout
    .split('\0')
    .filter((path) => path !== '');
  if (staged.length === 0) return 'clean';
  const committed = await git([
    '-c',
    'commit.gpgsign=false',
    'commit',
    '-q',
    '-m',
    message,
    // Exactly these: the agent's own staged work stays out.
    '--',
    ...staged.map((path) => `:(top,literal)${path}`),
  ]);
  if (committed.code === 0) return 'committed';
  // No identity lands here. It stays staged for the next run.
  await repository.log(`commit: not committed: ${firstLine(committed.stderr)}`);
  return 'commit-failed';
};

/** The library's commit, then main level with the remote's. The git lock must be held. */
export const commitLocked = async (
  repository: Repository,
  message: string
): Promise<Exclude<CommitResult, 'locked'>> => {
  const local = await commitLibrary(repository, message);
  if (local === 'commit-failed') return local;
  if (!(await repository.hasRemote())) return local;
  // Only main is synced from here; a branch comes in through land.
  const head = (await repository.git(['symbolic-ref', '--short', '-q', 'HEAD']))
    .stdout;
  if (head.trim() !== repository.main) return local;
  return syncMain(repository, local);
};

export const commit = async (
  repository: Repository,
  message: string,
  waitMs: number
): Promise<CommitResult> => {
  const held = await repository.hold(waitMs);
  if (held === undefined) return 'locked';
  try {
    return await commitLocked(repository, message);
  } finally {
    held.release();
  }
};
