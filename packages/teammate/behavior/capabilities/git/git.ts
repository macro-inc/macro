/**
 * The agent's own git, as typed calls on its live checkout: what changed,
 * a commit of it, a push. Every write takes the same git lock as the
 * library's committer (`heartbeat/committer.ts`), `bin/agent commit` and
 * landing, so the agent's commits never race them. Reads take no lock and
 * never the index's either.
 */
import { firstLine, syncMain } from '../heartbeat/commit.ts';
import { type Repository, upstreamRef } from '../heartbeat/repository.ts';

/**
 * A path's state on one side, as `git status` shows it: `.` unchanged, M
 * modified, T type changed, A added, D deleted, R renamed, C copied, U
 * unmerged, ? untracked.
 */
export const statusLetters = [
  '.',
  'M',
  'T',
  'A',
  'D',
  'R',
  'C',
  'U',
  '?',
] as const;
export type StatusLetter = (typeof statusLetters)[number];

const isLetter = (letter: string): letter is StatusLetter =>
  statusLetters.some((known) => known === letter);

/** A letter of `git status --porcelain=v2`; anything else is git saying something this doesn't read, and throws. */
const letterOf = (letter: string | undefined): StatusLetter => {
  if (letter !== undefined && isLetter(letter)) return letter;
  throw new Error(`git status gave an unknown state "${letter ?? ''}"`);
};

/** One changed path: its state in the index and in the tree. */
export type Changed = {
  readonly path: string;
  readonly staged: StatusLetter;
  readonly unstaged: StatusLetter;
  /** Where a rename came from. */
  readonly from?: string;
};

export type Status = {
  /** The branch the checkout is on, or undefined when detached. */
  readonly branch: string | undefined;
  /** Commits not on the remote's branch, and the remote's not here; undefined without one. */
  readonly ahead?: number;
  readonly behind?: number;
  readonly changed: readonly Changed[];
};

export type CommitOutcome =
  | {
      readonly result: 'committed';
      readonly sha: string;
      readonly files: readonly string[];
    }
  /** Nothing changed in what was asked for: no empty commit is made. */
  | { readonly result: 'nothing-to-commit' }
  /** The git lock stayed busy (the library committer or a landing); nothing changed, try again. */
  | { readonly result: 'locked' }
  | { readonly result: 'failed'; readonly reason: string };

export type PushOutcome =
  | { readonly result: 'pushed' | 'up-to-date' }
  /** No remote to push to: commits stay local. */
  | { readonly result: 'no-remote' }
  | { readonly result: 'not-on-main'; readonly branch: string | undefined }
  /** The remote moved and the tree has uncommitted changes: commit them first. */
  | {
      readonly result: 'uncommitted-changes';
      readonly paths: readonly string[];
    }
  /**
   * The remote's main and yours conflict: the rebase was aborted, your
   * commits stay local and unpushed, and your owner has been told once.
   */
  | { readonly result: 'conflict' }
  /** The fetch or the push failed (network, someone pushed meanwhile); try again. */
  | { readonly result: 'failed'; readonly reason: string }
  | { readonly result: 'locked' };

export type Commit = {
  readonly sha: string;
  readonly author: string;
  readonly at: string;
  readonly subject: string;
};

/** The kinds of change a commit's Conventional Commit header names. */
export const commitTypes = [
  'feat',
  'fix',
  'chore',
  'docs',
  'refactor',
  'test',
  'perf',
] as const;
export type CommitType = (typeof commitTypes)[number];

/**
 * A commit's message: given whole, or built from its parts. Either way its
 * first line is a Conventional Commit header, `type(scope): subject`.
 */
export type CommitMessage =
  | { readonly message: string }
  | {
      readonly type: CommitType;
      /** What part changed, e.g. `skills`, `memory`, `notes`, `agent`. */
      readonly scope?: string;
      readonly subject: string;
      /** Why, and anything else worth saying, after a blank line. */
      readonly body?: string;
    };

const headerLimit = 100;
const scopePattern = /^[a-z0-9][a-z0-9._/-]*$/;
const headerPattern = new RegExp(
  `^(${commitTypes.join('|')})(\\(([a-z0-9][a-z0-9._/-]*)\\))?!?: \\S`
);

/**
 * The commit message, its header a Conventional Commit one: built from
 * type, scope and subject, or a given message checked. Throws, saying what
 * is wrong, on anything else.
 */
export const commitMessage = (input: CommitMessage): string => {
  const message =
    'message' in input
      ? input.message.trim()
      : (() => {
          const subject = input.subject.trim();
          if (subject === '' || subject.includes('\n'))
            throw new Error('subject must be one line, not empty');
          if (!commitTypes.includes(input.type))
            throw new Error(`type must be one of ${commitTypes.join(', ')}`);
          const scope = input.scope?.trim() ?? '';
          if (scope !== '' && !scopePattern.test(scope))
            throw new Error(
              'scope must be lower case: letters, digits, ".", "_", "/" or "-"'
            );
          const header = `${input.type}${scope === '' ? '' : `(${scope})`}: ${subject}`;
          const body = input.body?.trim() ?? '';
          return body === '' ? header : `${header}\n\n${body}`;
        })();
  const [header = ''] = message.split('\n');
  if (!headerPattern.test(header))
    throw new Error(
      `the message must start with a Conventional Commit header, "type(scope): subject" with type one of ${commitTypes.join(', ')}, e.g. "feat(skills): add invoice export"`
    );
  if (header.length > headerLimit)
    throw new Error(`the header must be at most ${headerLimit} characters`);
  return message;
};

/** The most a diff returns before it is cut. */
export const diffLimit = 100_000;
const historyLimit = 100;

/** Reads never take the index's lock: a commit holding it must not fail for a look. */
const reading =
  ({ git }: Pick<Repository, 'git'>): Repository['git'] =>
  // TypeScript 7.1.0-beta drops this contextual type; see heartbeat/live.ts.
  (args, options: Parameters<Repository['git']>[1] = {}) =>
    git(['-c', 'core.quotePath=false', ...args], {
      ...options,
      env: { ...options.env, GIT_OPTIONAL_LOCKS: '0' },
    });

/**
 * Paths as literal pathspecs from the repository's top. Refuses an
 * absolute path, one leaving the repository, an option, or none at all.
 */
export const pathspecs = (paths: readonly string[]): string[] => {
  if (paths.length === 0) throw new Error('paths must name at least one path');
  return paths.map((path) => {
    const trimmed = path.trim();
    if (
      trimmed === '' ||
      trimmed.startsWith('/') ||
      trimmed.startsWith('-') ||
      trimmed.split('/').includes('..')
    )
      throw new Error(
        `"${path}" isn't a path inside your repository (relative, no "..")`
      );
    return `:(top,literal)${trimmed}`;
  });
};

/** `git status --porcelain=v2 --branch`, read. */
export const parseStatus = (porcelain: string): Status => {
  let branch: string | undefined;
  let ahead: number | undefined;
  let behind: number | undefined;
  const changed: Changed[] = [];
  for (const line of porcelain.split('\n')) {
    if (line.startsWith('# branch.head ')) {
      const head = line.slice('# branch.head '.length);
      branch = head === '(detached)' ? undefined : head;
    } else if (line.startsWith('# branch.ab ')) {
      const [plus, minus] = line.slice('# branch.ab '.length).split(' ');
      ahead = Math.abs(Number(plus));
      behind = Math.abs(Number(minus));
    } else if (line.startsWith('1 ')) {
      const fields = line.split(' ');
      const xy = fields[1] ?? '';
      changed.push({
        path: fields.slice(8).join(' '),
        staged: letterOf(xy[0]),
        unstaged: letterOf(xy[1]),
      });
    } else if (line.startsWith('2 ')) {
      const fields = line.split(' ');
      const xy = fields[1] ?? '';
      const [path = '', from = ''] = fields.slice(9).join(' ').split('\t');
      changed.push({
        path,
        staged: letterOf(xy[0]),
        unstaged: letterOf(xy[1]),
        from,
      });
    } else if (line.startsWith('u ')) {
      const fields = line.split(' ');
      changed.push({
        path: fields.slice(10).join(' '),
        staged: 'U',
        unstaged: 'U',
      });
    } else if (line.startsWith('? ')) {
      changed.push({ path: line.slice(2), staged: '?', unstaged: '?' });
    }
  }
  return {
    branch,
    ...(ahead === undefined ? {} : { ahead }),
    ...(behind === undefined ? {} : { behind }),
    changed,
  };
};

export const status = async (repository: Repository): Promise<Status> => {
  const read = await reading(repository)([
    'status',
    '--porcelain=v2',
    '--branch',
    '--untracked-files=all',
  ]);
  if (read.code !== 0)
    throw new Error(`git status failed: ${firstLine(read.stderr)}`);
  return parseStatus(read.stdout);
};

export const diff = async (
  repository: Repository,
  paths?: readonly string[]
): Promise<{
  readonly diff: string;
  /** New files git doesn't track yet: they aren't in `diff`. */
  readonly untracked: readonly string[];
  readonly truncated: boolean;
}> => {
  const specs = paths === undefined ? [':/'] : pathspecs(paths);
  const git = reading(repository);
  const shown = await git(['diff', 'HEAD', '--', ...specs]);
  if (shown.code !== 0)
    throw new Error(`git diff failed: ${firstLine(shown.stderr)}`);
  const others = await git([
    'ls-files',
    '--others',
    '--exclude-standard',
    '--',
    ...specs,
  ]);
  const truncated = shown.stdout.length > diffLimit;
  return {
    diff: truncated ? shown.stdout.slice(0, diffLimit) : shown.stdout,
    untracked: others.stdout.split('\n').filter((line) => line !== ''),
    truncated,
  };
};

/** Commits every change, or only `paths`, under the git lock. Never an empty commit; never a push. */
export const commit = async (
  repository: Repository,
  input: CommitMessage & { readonly paths?: readonly string[] },
  waitMs: number
): Promise<CommitOutcome> => {
  const message = commitMessage(input);
  const specs = input.paths === undefined ? [':/'] : pathspecs(input.paths);
  const held = await repository.hold(waitMs);
  if (held === undefined) return { result: 'locked' };
  try {
    const { git } = repository;
    const added = await git(['add', '-A', '--', ...specs]);
    if (added.code !== 0)
      return { result: 'failed', reason: firstLine(added.stderr) };
    if ((await git(['diff', '--cached', '--quiet', '--', ...specs])).code === 0)
      return { result: 'nothing-to-commit' };
    const committed = await git([
      '-c',
      'commit.gpgsign=false',
      'commit',
      '-q',
      '-m',
      message,
      // Only what was asked for: anything else staged stays staged.
      ...(input.paths === undefined ? [] : ['--', ...specs]),
    ]);
    if (committed.code !== 0)
      return {
        result: 'failed',
        reason: firstLine(committed.stderr || committed.stdout),
      };
    const sha = (await git(['rev-parse', 'HEAD'])).stdout.trim();
    const files = (
      await git(['show', '--name-only', '--format=', '-z', 'HEAD'])
    ).stdout
      .split('\0')
      .filter((file) => file !== '');
    return { result: 'committed', sha, files };
  } finally {
    held.release();
  }
};

/**
 * Pushes main under the git lock: fetch, then push when the remote's main
 * is in yours; when it moved, `pull --rebase` first (a clean tree only).
 * Never forces; a conflict is aborted and reported.
 */
export const push = async (
  repository: Repository,
  waitMs: number
): Promise<PushOutcome> => {
  const held = await repository.hold(waitMs);
  if (held === undefined) return { result: 'locked' };
  try {
    const { git, main, remote } = repository;
    const head = (
      await git(['symbolic-ref', '--short', '-q', 'HEAD'])
    ).stdout.trim();
    if (head !== main)
      return { result: 'not-on-main', branch: head === '' ? undefined : head };
    if (!(await repository.hasRemote())) return { result: 'no-remote' };
    const upstream = upstreamRef(repository);
    const fetched = await git([
      'fetch',
      '-q',
      remote,
      `+refs/heads/${main}:${upstream}`,
    ]);
    const noRemoteMain = /couldn't find remote ref/.test(fetched.stderr);
    if (fetched.code !== 0 && !noRemoteMain)
      return { result: 'failed', reason: firstLine(fetched.stderr) };
    const inMine =
      noRemoteMain ||
      (await git(['merge-base', '--is-ancestor', upstream, 'HEAD'])).code === 0;
    if (!inMine) {
      const dirty = (await status(repository)).changed.map(({ path }) => path);
      if (dirty.length > 0)
        return { result: 'uncommitted-changes', paths: dirty };
      const synced = await syncMain(repository, 'clean');
      if (synced === 'rebase-conflict') return { result: 'conflict' };
      if (synced === 'pushed') return { result: 'pushed' };
      if (synced === 'clean' || synced === 'committed')
        return { result: 'up-to-date' };
      return { result: 'failed', reason: synced };
    }
    if (
      !noRemoteMain &&
      (await git(['rev-parse', upstream])).stdout.trim() ===
        (await git(['rev-parse', 'HEAD'])).stdout.trim()
    )
      return { result: 'up-to-date' };
    const pushed = await git(['push', '-q', remote, `HEAD:${main}`]);
    if (pushed.code === 0) return { result: 'pushed' };
    return {
      result: 'failed',
      reason:
        pushed.stderr
          .split('\n')
          .find((line) => /rejected|error|fatal|denied/i.test(line))
          ?.trim()
          .slice(0, 300) ?? firstLine(pushed.stderr),
    };
  } finally {
    held.release();
  }
};

/** The newest `count` commits on the checkout's branch. */
export const history = async (
  repository: Repository,
  count: number
): Promise<readonly Commit[]> => {
  if (!Number.isInteger(count) || count < 1 || count > historyLimit)
    throw new Error(`count must be a whole number from 1 to ${historyLimit}`);
  const read = await reading(repository)([
    'log',
    '-n',
    String(count),
    '--format=%H%x1f%an%x1f%aI%x1f%s',
  ]);
  if (read.code !== 0)
    throw new Error(`git log failed: ${firstLine(read.stderr)}`);
  return read.stdout
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => {
      const [sha = '', author = '', at = '', subject = ''] = line.split('\x1f');
      return { sha, author, at, subject };
    });
};
