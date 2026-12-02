/**
 * Your own git: see what changed in your repository, commit it, push it.
 * Commit your own changes frequently and often, with Conventional Commit
 * messages, and push.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { limits } from '../heartbeat/config.ts';

/** The agent's own commit and push: one span each, with the outcome as a class and ids only. */
const commitSpan = 'agent.git.commit';
const pushSpan = 'agent.git.push';

import { type Needs, repositoryOf } from '../heartbeat/live.ts';
import {
  type Commit,
  type CommitMessage,
  type CommitOutcome,
  commit as commitChanges,
  diff as diffOf,
  history as historyOf,
  type PushOutcome,
  push as pushMain,
  type Status,
  status as statusOf,
} from './git.ts';

/**
 * What changed in your repository: the branch, how far it is ahead of and
 * behind the remote's, and each changed path with its state in the index
 * and the tree (`git status` letters: M modified, A added, D deleted, R
 * renamed, ? untracked, . unchanged).
 */
export const status = (context: Needs): Promise<Status> =>
  statusOf(repositoryOf(context));

/**
 * The changes not yet committed, as a unified diff against the last commit,
 * for every path or only `paths` (relative to the repository's top), with
 * the new files git doesn't track yet listed apart. A diff over 100,000
 * characters is cut (`truncated`).
 */
export const diff = (
  context: Needs,
  input: { readonly paths?: readonly string[] } = {}
): ReturnType<typeof diffOf> => diffOf(repositoryOf(context), input.paths);

/**
 * Commit your changes: every change, or only `paths` (relative to the
 * repository's top). The message is a Conventional Commit: give `type`
 * (feat, fix, chore, docs, refactor, test or perf), an optional `scope`
 * (the part that changed: skills, memory, notes, agent...), a one-line
 * `subject` and an optional `body` saying why, and the header is built, e.g.
 * `feat(skills): add invoice export`; or give a whole `message` that starts
 * with one. Commit frequently and often, a step at a time, then push. It takes the same lock as your
 * library's own commits and your landings, so they never race: `locked`
 * means one was running, and nothing changed; try again. Nothing changed is
 * `nothing-to-commit`: no empty commit is made. It doesn't push.
 */
export const commit = (
  context: Needs,
  input: CommitMessage & { readonly paths?: readonly string[] }
): Promise<CommitOutcome> =>
  context.trace(commitSpan, async (span) => {
    span.set('agent.git.paths_given', input.paths !== undefined);
    const outcome = await commitChanges(
      repositoryOf(context),
      input,
      limits.commitLockWait
    );
    span.set('agent.git.result', outcome.result);
    if (outcome.result === 'committed') {
      span.set('agent.git.sha', outcome.sha.slice(0, 12));
      span.set('agent.git.files', outcome.files.length);
    }
    if (outcome.result === 'failed') span.fail?.(outcome.result);
    return outcome;
  });

/**
 * Push main to your repository's remote, under the same lock. When the
 * remote's main moved, your commits are replayed on top of it; changes you
 * haven't committed stay where they are, unless the remote changed one of
 * those files (`uncommitted-changes` names them: commit them, then push
 * again). Never forces: a `conflict` is aborted, your commits stay local,
 * and your owner has been told; settle it as your repository section says.
 * `up-to-date` means nothing to push.
 */
export const push = (context: Needs): Promise<PushOutcome> =>
  context.trace(pushSpan, async (span) => {
    const outcome = await pushMain(
      repositoryOf(context),
      limits.commitLockWait
    );
    span.set('agent.git.result', outcome.result);
    if (outcome.result === 'conflict' || outcome.result === 'failed')
      span.fail?.(outcome.result);
    return outcome;
  });

/** The newest `count` commits (1 to 100, default 10) on the branch you are on: SHA, author, when, subject. */
export const history = (
  context: Needs,
  input: { readonly count?: number } = {}
): Promise<readonly Commit[]> =>
  historyOf(repositoryOf(context), input.count ?? 10);

export const gitModule = module({
  name: 'git',
  summary:
    'Your own git: what changed, commits with your message, and pushes, under the same lock as every other commit.',
  file: import.meta.path,
  functions: { status, diff, commit, push, history },
});

export const gitCapabilities = behavior<Needs>().capability(gitModule);
