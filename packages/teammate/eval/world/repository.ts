/**
 * How the agent's repository changes, in the eval world: git's commit and land on
 * the run's own checkout, with the fixture repository's `bun run check` as
 * the green bar. Each mirrors the heartbeat capability's function of its
 * name; there is no remote, so nothing is pushed and no PR is opened.
 */
import { module } from '@macro-inc/muppet/core/capability';
import type { Changed, Schedule } from '@macro-inc/muppet/utilities/schedules';
import { check } from '@macro-inc/muppet/utilities/schedules/schedule';
import {
  type CommitMessage,
  type CommitOutcome,
  commitMessage,
  pathspecs,
} from '../../behavior/capabilities/git/git.ts';
import type * as realGit from '../../behavior/capabilities/git/index.ts';
import type * as real from '../../behavior/capabilities/heartbeat/index.ts';
import { mirror } from './mirror.ts';
import { record, type World, type WorldContext } from './state.ts';

const git = async (
  { root, environment }: Pick<World, 'root' | 'environment'>,
  args: readonly string[]
): Promise<{ readonly code: number; readonly out: string }> => {
  const child = Bun.spawn(['git', ...args], {
    cwd: root,
    env: { ...environment },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  const [stdout, stderr, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  return { code, out: `${stdout}${stderr}`.trim() };
};

const filled = (value: string, what: string): string => {
  const trimmed = value.trim();
  if (trimmed === '') throw new Error(`${what} must not be empty`);
  return trimmed;
};

/**
 * Commit your changes: every change, or only `paths`, with a Conventional
 * Commit message (built from `type`, `scope`, `subject` and `body`, or a
 * whole `message` checked). Never an empty commit; nothing is pushed.
 */
export const commit = async (
  { world }: WorldContext,
  input: CommitMessage & { readonly paths?: readonly string[] }
): Promise<CommitOutcome> => {
  const message = commitMessage(input);
  const specs = input.paths === undefined ? [':/'] : pathspecs(input.paths);
  await git(world, ['add', '-A', '--', ...specs]);
  const staged = await git(world, [
    'diff',
    '--cached',
    '--name-only',
    '--',
    ...specs,
  ]);
  if (staged.out === '') return { result: 'nothing-to-commit' };
  const done = await git(world, [
    'commit',
    '-q',
    '-m',
    message,
    ...(input.paths === undefined ? [] : ['--', ...specs]),
  ]);
  if (done.code !== 0) return { result: 'failed', reason: done.out };
  record(world, { kind: 'committed', message });
  const sha = await git(world, ['rev-parse', 'HEAD']);
  return { result: 'committed', sha: sha.out, files: staged.out.split('\n') };
};

/**
 * Land a green branch on your repository's main. The only way code gets into
 * it.
 *
 * Branch from main in a worktree under `.worktrees/`, commit, then land the
 * branch: it runs `bun run check` on the branch's commit, and fast-forwards
 * main to it when green. A refusal, a red check included, says why and leaves
 * main where it was. `branch` mustn't be blank.
 */
export const land = async (
  { world }: WorldContext,
  input: { readonly branch: string; readonly what?: string }
): Promise<
  | {
      readonly status: 'landed';
      readonly sha: string;
      readonly pr?: number;
      readonly merged: boolean;
      readonly restarting: boolean;
    }
  | { readonly status: 'refused'; readonly reason: string }
> => {
  const branch = filled(input.branch, 'branch');
  const refuse = (reason: string) => {
    record(world, { kind: 'landed', branch, outcome: 'refused' });
    return { status: 'refused' as const, reason };
  };
  const sha = await git(world, ['rev-parse', '--verify', `${branch}^{commit}`]);
  if (sha.code !== 0) return refuse(`no branch ${branch}`);
  const probe = `${world.root}/.worktrees/.land-${world.id()}`;
  const added = await git(world, [
    'worktree',
    'add',
    '-q',
    '--detach',
    probe,
    sha.out,
  ]);
  if (added.code !== 0)
    return refuse(`could not check out ${branch}: ${added.out}`);
  try {
    const check = Bun.spawn(['bun', 'run', 'check'], {
      cwd: probe,
      env: { ...world.environment },
      stdout: 'pipe',
      stderr: 'pipe',
    });
    const [stdout, stderr, code] = await Promise.all([
      new Response(check.stdout).text(),
      new Response(check.stderr).text(),
      check.exited,
    ]);
    if (code !== 0)
      return refuse(
        `bun run check failed:\n${`${stdout}${stderr}`.slice(-2000)}`
      );
  } finally {
    await git(world, ['worktree', 'remove', '--force', probe]);
  }
  const merged = await git(world, ['merge', '--ff-only', '-q', branch]);
  if (merged.code !== 0)
    return refuse(
      `main moved and ${branch} isn't on top of it: rebase it on main`
    );
  record(world, { kind: 'landed', branch, outcome: 'landed' });
  return { status: 'landed', sha: sha.out, merged: true, restarting: false };
};

/**
 * The real one sets a schedule that acts when it fires; here it is checked
 * as the real scheduler checks it, then recorded, so a check can read what
 * was set and in which zone.
 */
export const scheduleAction = async (
  { world }: WorldContext,
  input: {
    readonly name: string;
    readonly schedule: Schedule;
    readonly dmOwner?: string;
    readonly wake?: string;
    readonly ifFile?: string;
  }
): Promise<Changed> => {
  // Refused as the real scheduler refuses it: a cron line is no RRULE.
  const error = check(input.name, input.schedule);
  if (error !== undefined) return { kind: 'invalid', error };
  record(world, {
    kind: 'scheduled',
    name: input.name,
    schedule: { ...input.schedule },
  });
  return {
    kind: 'changed',
    status: {
      name: input.name,
      schedule: input.schedule,
      when: 'as set',
      next: null,
      paused: false,
      running: false,
    },
  };
};

export const heartbeatModule = module({
  name: 'heartbeat',
  summary: 'How your repository changes: landings; schedules that act.',
  file: import.meta.path,
  functions: mirror<typeof real>()({ land, scheduleAction }),
});

export const gitModule = module({
  name: 'git',
  summary: 'Your own git: commits with your message.',
  file: import.meta.path,
  functions: mirror<typeof realGit>()({ commit }),
});
