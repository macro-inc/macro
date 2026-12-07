/**
 * How code gets into the agent's repository: local main fast-forwards to a
 * local branch that is green, main is pulled and pushed like any commit, and
 * the agent restarts onto the new code once nothing is running.
 *
 * Green is the repository's own check (`bun run check`) passing in a fresh
 * worktree of exactly that SHA, under `.worktrees/` so it resolves the
 * packages the live checkout has. A red check refuses and main doesn't move.
 * Only with a GitHub remote and the agent's GitHub token is green instead
 * CI's check job on a PR; GitHub is told afterwards, and never merges.
 *
 * The git lock is held from the first rebase to the last push, the check
 * included. A fast-forward onto the exact SHA that was checked needs main to
 * stand still, and state is committed to main at any moment; without the lock
 * every state commit would send the branch back for another check. A commit
 * waits 60s and then leaves its change in the tree for the next commit, so
 * nothing is lost.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/trace.ts';
import type { Ran } from '../../context/shell.ts';
import type { TestLine } from '../jobs/tests.ts';
import { commitLocked, syncMain } from './commit.ts';
import { branchRef, type Repository } from './repository.ts';
import { changesOf, summaryOf, untestedProblems } from './test-gates.ts';

export type CheckRun = {
  readonly name: string;
  readonly status: string;
  readonly conclusion: string | null;
  readonly head_sha: string;
  readonly app: string | null;
};
/** `dependencies`: the SHA changes what packages the agent runs on, which only a new image can bring. */
export type CiState = 'green' | 'red' | 'pending' | 'dependencies';

/** What the agent is told when a branch changes its packages. */
export const needsImage = 'dependency changes need a new image';

const lockfile = 'bun.lock';
const manifest = 'package.json';
const dependencyFields = [
  'dependencies',
  'devDependencies',
  'optionalDependencies',
  'peerDependencies',
] as const;

const parsedManifest = (text: string): unknown => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

/** A manifest's dependency fields, as comparable text; unreadable text compares as itself. */
const dependenciesOf = (text: string | undefined): string => {
  // No package.json declares no dependencies.
  const parsed = parsedManifest(text ?? '{}');
  if (typeof parsed !== 'object' || parsed === null) return text ?? '';
  return JSON.stringify(
    dependencyFields.map((field) =>
      field in parsed ? Reflect.get(parsed, field) : undefined
    )
  );
};

/** Whether going from `before` to `after` (package.json texts) changes a dependency. */
export const changesDependencies = (
  before: string | undefined,
  after: string | undefined
): boolean => dependenciesOf(before) !== dependenciesOf(after);
export type Pr = {
  readonly number: number;
  readonly title: string;
  readonly baseRefName: string;
};

const passed: readonly string[] = ['success', 'neutral', 'skipped'];
const actions = 'github-actions';

/** Green means the check job ran on exactly this SHA, on GitHub Actions, and nothing on that SHA failed. */
export const ciVerdict = (
  runs: readonly CheckRun[],
  sha: string,
  job: string
): CiState => {
  const mine = runs.filter(
    (run) => run.head_sha === sha && run.app === actions
  );
  if (
    mine.some(
      (run) =>
        run.status === 'completed' && !passed.includes(run.conclusion ?? '')
    )
  )
    return 'red';
  if (mine.some((run) => run.status !== 'completed')) return 'pending';
  return mine.some((run) => run.name === job && run.conclusion === 'success')
    ? 'green'
    : 'pending';
};

/** `| 2026-11-03T10:15 | repo#n | title | what |`: one row of the merge log. */
export const mergeRow = (
  repo: string,
  number: string | number,
  pr: { readonly title: string; readonly mergedAt: string | null },
  what = ''
): string =>
  `| ${pr.mergedAt === null ? 'null' : pr.mergedAt.slice(0, 16)} | ${repo.replace(/^[^/]*\//, '')}#${number} | ${pr.title} | ${what} |`;

/** The row for a landing with no PR. */
export const localRow = (
  branch: string,
  sha: string,
  at: string,
  what: string
): string =>
  `| ${at.slice(0, 16)} | local@${sha.slice(0, 12)} | ${branch} | ${what} |`;

export type LandDeps = {
  /** The GitHub side: only with a GitHub remote and the agent's GitHub token. */
  readonly github:
    | undefined
    | {
        /** `owner/name`. */
        readonly repo: string;
        /** The branch's open PR, or undefined. */
        readonly pr: (branch: string) => Promise<Pr | undefined>;
        readonly merged: (number: number) => Promise<boolean>;
      };
  /** Whether the SHA is green: the repository's own check (`worktreeCheck`), or CI on GitHub. */
  readonly ci: (sha: string) => Promise<CiState>;
  /** A fresh empty directory outside the repository, and its removal. */
  readonly scratch: {
    readonly make: () => Promise<string>;
    readonly remove: (path: string) => Promise<void>;
  };
  readonly appendMerge: (row: string) => Promise<void>;
  /**
   * Records that the agent restarts onto what landed, after it is pushed
   * (`restartPending`): the agent's process restarts once nothing is
   * running. A landing records it at once; any other move of HEAD waits for
   * the next heartbeat commit (`restartOnHeadMove`). Undefined where nothing
   * supervises the agent; its new code then takes effect when it is next
   * started.
   */
  readonly restartPending:
    | ((landed: {
        readonly sha: string;
        readonly branch: string;
      }) => Promise<void>)
    | undefined;
  readonly pollMs: number;
  readonly ciTimeoutMs: number;
  readonly lockWaitMs: number;
  readonly mergedPollMs: number;
  readonly mergedTimeoutMs: number;
};

export type Landed =
  | {
      readonly status: 'landed';
      readonly sha: string;
      /** The PR that landed, or undefined without GitHub. */
      readonly pr: number | undefined;
      /** Whether GitHub marked the PR merged. */
      readonly merged: boolean;
      /** Whether the agent restarts onto it, once nothing is running. */
      readonly restarting: boolean;
    }
  | { readonly status: 'refused'; readonly reason: string };

const refuse = (reason: string): Landed => ({ status: 'refused', reason });
const attempts = 3;
const short = (sha: string): string => sha.slice(0, 12);

/** Waits until `check` is no longer pending, or the time is up. */
const settled = async <Value>(
  { clock }: Pick<Repository, 'clock'>,
  check: () => Promise<Value>,
  pending: (value: Value) => boolean,
  pollMs: number,
  timeoutMs: number
): Promise<Value> => {
  const deadline = clock.now().add({ milliseconds: timeoutMs });
  for (;;) {
    const value = await check();
    if (!pending(value) || Temporal.Instant.compare(clock.now(), deadline) >= 0)
      return value;
    await clock.sleep(pollMs);
  }
};

/** The worktree that has `branch` checked out, from `git worktree list --porcelain`. */
export const worktreeOf = (
  listing: string,
  branch: string
): string | undefined =>
  listing
    .split('\n\n')
    .find((block) => block.split('\n').includes(`branch ${branchRef(branch)}`))
    ?.match(/^worktree (.+)$/m)?.[1];

/** Rebases in the worktree that has the branch out, or a temporary one: the live checkout never leaves main. Returns why it failed, or undefined. */
const rebaseOnMain = async (
  { git, main }: Repository,
  branch: string,
  scratch: LandDeps['scratch']
): Promise<string | undefined> => {
  const existing = worktreeOf(
    (await git(['worktree', 'list', '--porcelain'])).stdout,
    branch
  );
  const temporary = existing === undefined ? await scratch.make() : undefined;
  const where = existing ?? temporary ?? '';
  try {
    if (temporary !== undefined) {
      const added = await git(['worktree', 'add', '-q', temporary, branch]);
      if (added.code !== 0)
        return `can't check out ${branch} to rebase it: ${added.stderr.trim().slice(0, 200)}`;
    }
    const rebased = await git(
      ['-c', 'commit.gpgsign=false', 'rebase', '-q', main],
      { cwd: where }
    );
    if (rebased.code === 0) return undefined;
    await git(['rebase', '--abort'], { cwd: where });
    return `${branch} doesn't rebase cleanly on local ${main}; rebase it yourself and rerun: ${(rebased.stderr || rebased.stdout).trim().slice(0, 300)}`;
  } finally {
    if (temporary !== undefined) {
      await git(['worktree', 'remove', '--force', temporary]);
      await scratch.remove(temporary);
    }
  }
};

/**
 * The repository's own check as `ci`: `check` run in a fresh worktree of
 * exactly the SHA, made by `checkouts` under `.worktrees/` so it resolves the
 * live checkout's packages, which are the image's. A SHA that changes them
 * (bun.lock, or a dependency in package.json) is refused before the check:
 * the image has no others, so it would fail to boot.
 */
export const worktreeCheck =
  ({
    repository: { git, main },
    checkouts,
    run,
    check,
    prepare,
    failed,
    tested,
    now,
    trace,
  }: {
    readonly repository: Pick<Repository, 'git' | 'main'>;
    readonly checkouts: LandDeps['scratch'];
    /** Runs a program as the agent, in `cwd`. */
    readonly run: (
      argv: readonly string[],
      options: { readonly cwd: string }
    ) => Promise<Ran>;
    readonly check: readonly string[];
    /**
     * Lays the checkout's own patches over the packages the check runs on,
     * as a boot would: why one of them doesn't apply, or undefined.
     */
    readonly prepare: (checkout: string) => Promise<string | undefined>;
    /** Told the check's output when it fails. */
    readonly failed: (sha: string, output: string) => Promise<void>;
    /** Told how the tests came out, for Activity: every check, and a branch refused for a missing test. */
    readonly tested: (line: TestLine) => Promise<void>;
    /** The time of a line. */
    readonly now: () => string;
    /** Spans the check: `agent.brain.tests`, whose duration is the check's, with its counts. */
    readonly trace: Trace;
  }) =>
  async (sha: string): Promise<CiState> => {
    const checkout = await checkouts.make();
    try {
      const added = await git([
        'worktree',
        'add',
        '-q',
        '--detach',
        checkout,
        sha,
      ]);
      if (added.code !== 0) {
        await failed(sha, added.stderr);
        return 'red';
      }
      const changed = (
        await git(['diff', '--name-only', main, sha])
      ).stdout.split('\n');
      const shown = async (ref: string): Promise<string | undefined> => {
        const read = await git(['show', `${ref}:${manifest}`]);
        return read.code === 0 ? read.stdout : undefined;
      };
      if (
        changed.includes(lockfile) ||
        (changed.includes(manifest) &&
          changesDependencies(await shown(main), await shown(sha)))
      ) {
        await failed(sha, needsImage);
        return 'dependencies';
      }
      return await trace('agent.brain.tests', async (span) => {
        span.set('tests.sha', sha);
        // Every outcome reaches Activity, and its counts the span.
        const report = async (line: TestLine): Promise<void> => {
          span.set('tests.outcome', line.outcome);
          span.set('tests.count', line.pass + line.fail + line.skip);
          span.set('tests.passed', line.pass);
          span.set('tests.failed', line.fail);
          span.set('tests.skipped', line.skip);
          if (line.outcome !== 'passed') span.fail?.(line.outcome);
          await tested(line);
        };

        const tip = (await git(['log', '-1', '--format=%B', sha])).stdout;
        const untested = untestedProblems(
          changesOf((await git(['diff', '--name-status', main, sha])).stdout),
          tip,
          (await git(['ls-tree', '-r', '--name-only', sha])).stdout.split('\n')
        );
        if (untested.length > 0) {
          await failed(sha, untested.join('\n'));
          await report({
            sha,
            outcome: 'untested',
            pass: 0,
            fail: 0,
            skip: 0,
            failing: [],
            reason: untested.join(' '),
            at: now(),
          });
          return 'red';
        }
        const unpatched = await prepare(checkout);
        if (unpatched !== undefined) {
          span.fail?.('unpatched');
          await failed(sha, unpatched);
          return 'red';
        }
        const checked = await run(check, { cwd: checkout });
        const output = `${checked.stdout}\n${checked.stderr}`;
        const summary = summaryOf(output);
        await report({
          sha,
          outcome: checked.code === 0 ? 'passed' : 'failed',
          ...(summary === undefined
            ? {
                pass: 0,
                fail: 0,
                skip: 0,
                failing: [],
                reason: `no test summary: ${output.trim().split('\n').slice(-3).join(' ')}`,
              }
            : { ...summary, failing: summary.failing.slice(0, 20) }),
          at: now(),
        });
        if (checked.code === 0) return 'green';
        await failed(sha, output);
        return 'red';
      });
    } finally {
      await git(['worktree', 'remove', '--force', checkout]);
      await checkouts.remove(checkout);
    }
  };

/** Lands the branch, then, once the git lock is free again, records the restart onto it as pending. */
export const land = async (
  repository: Repository,
  branch: string,
  what: string,
  deps: LandDeps
): Promise<Landed> => {
  const landed = await landHeld(repository, branch, what, deps);
  if (landed.status === 'landed')
    await deps.restartPending?.({ sha: landed.sha, branch });
  return landed;
};

const landHeld = async (
  repository: Repository,
  branch: string,
  what: string,
  deps: LandDeps
): Promise<Landed> => {
  const { git, main, remote } = repository;
  const { github } = deps;
  const head = (await git(['symbolic-ref', '--short', '-q', 'HEAD'])).stdout;
  if (head.trim() !== main)
    return refuse(
      `the live checkout is on ${head.trim() || 'a detached HEAD'}, not ${main}.`
    );
  if (
    branch === main ||
    branch.startsWith('-') ||
    (await git(['rev-parse', '--verify', '-q', branchRef(branch)])).code !== 0
  )
    return refuse(`no local branch ${branch} to land.`);
  const pr = await github?.pr(branch);
  if (github !== undefined) {
    if (pr === undefined)
      return refuse(
        `${branch} has no open PR, so CI won't run on it. Push it and open one.`
      );
    if (pr.baseRefName !== main)
      return refuse(`PR #${pr.number} targets ${pr.baseRefName}, not ${main}.`);
  }

  const held = await repository.hold(deps.lockWaitMs);
  if (held === undefined) return refuse('the git lock stayed busy; rerun.');
  try {
    for (let attempt = 1; attempt <= attempts; attempt += 1) {
      // What the library wrote goes on main first (never the agent's own
      // uncommitted work), and main takes in the remote's, so the branch
      // lands on top of both. A pull that conflicts leaves main local: a
      // branch that settles the conflict lands all the same.
      await commitLocked(repository, `land: state before ${branch}`);

      const onMain = await git([
        'merge-base',
        '--is-ancestor',
        main,
        branchRef(branch),
      ]);
      if (onMain.code !== 0) {
        const failed = await rebaseOnMain(repository, branch, deps.scratch);
        if (failed !== undefined) return refuse(failed);
      }
      const sha = (await git(['rev-parse', branchRef(branch)])).stdout.trim();
      if (github !== undefined) {
        const pushed = await git([
          'push',
          '-q',
          '--force',
          remote,
          `${sha}:${branchRef(branch)}`,
        ]);
        if (pushed.code !== 0)
          return refuse(
            `can't push ${branch}: ${pushed.stderr.trim().slice(0, 300)}`
          );
      }

      const ci = await settled(
        repository,
        () => deps.ci(sha),
        (state) => state === 'pending',
        deps.pollMs,
        deps.ciTimeoutMs
      );
      if (ci === 'red')
        return refuse(
          `the check failed on ${short(sha)}; ${main} didn't move.`
        );
      if (ci === 'dependencies')
        return refuse(
          `${needsImage}: ${short(sha)} changes bun.lock or a dependency in package.json; ${main} didn't move. Keep to the packages you have.`
        );
      if (ci === 'pending')
        return refuse(
          `the check didn't finish on ${short(sha)} in time; ${main} didn't move. Rerun.`
        );

      // Touches only the files the branch changed; refuses rather than overwrite someone's uncommitted edit.
      const forwarded = await git(['merge', '-q', '--ff-only', sha]);
      if (forwarded.code !== 0) {
        await repository.log(
          `land: fast-forward refused, trying again: ${forwarded.stderr.trim().slice(0, 300)}`
        );
        continue;
      }

      const at = isoText(repository.clock.now());
      const restarting = deps.restartPending !== undefined;
      if (github === undefined || pr === undefined) {
        await deps.appendMerge(
          localRow(branch, sha, at, what || `landed ${short(sha)}`)
        );
        await commitLocked(repository, `merge log: ${branch}`);
        return {
          status: 'landed',
          sha,
          pr: undefined,
          merged: false,
          restarting,
        };
      }

      const pushed = await syncMain(repository, 'clean');
      if (pushed !== 'pushed' && pushed !== 'clean')
        await repository.log(
          `land: ${short(sha)} is on local ${main}; it isn't pushed (${pushed}) and the next commit retries it.`
        );
      const merged =
        pushed === 'pushed' &&
        (await settled(
          repository,
          () => github.merged(pr.number).catch(() => false),
          (done) => !done,
          deps.mergedPollMs,
          deps.mergedTimeoutMs
        ));
      if (merged)
        await git(['push', '-q', remote, '--delete', branchRef(branch)]);
      else
        await repository.log(
          `land: PR #${pr.number} isn't marked merged yet; its branch stays on GitHub.`
        );
      await deps.appendMerge(
        mergeRow(
          github.repo,
          pr.number,
          { title: pr.title, mergedAt: at },
          what || `landed ${short(sha)}`
        )
      );
      await commitLocked(repository, `merge log: #${pr.number}`);
      return { status: 'landed', sha, pr: pr.number, merged, restarting };
    }
    return refuse(
      `the live checkout kept refusing the fast-forward; ${branch} and ${main} are unchanged. It has uncommitted changes in files ${branch} changes: commit them with git's commit (or undo them), then land again.`
    );
  } finally {
    held.release();
  }
};
