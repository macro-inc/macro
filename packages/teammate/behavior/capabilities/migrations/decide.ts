/**
 * Applying or declining a migration in the brain: the git work behind
 * `applyMigration` and `declineMigration`. Both hold the git lock from start
 * to push, so no commit or pull of the agent's own runs in between.
 *
 * Applying commits whatever was pending first, so the work tree is clean
 * before `main.ts` runs and what changed after is the migration's alone; a
 * change outside its `touches` (or under `.migrations/`, or the secrets
 * file) is put back and the migration fails. The change is one commit,
 * "migration NN: <title>" with a `Macro-Migration: N` trailer; the decision
 * is written into the manifest and committed after it; then main is pulled
 * and pushed.
 */

import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import type { Disk } from '../../context/disk.ts';
import type { Ran } from '../../context/shell.ts';
import {
  type CommitResult,
  commitLocked,
  pullMain,
} from '../heartbeat/commit.ts';
import type { Repository } from '../heartbeat/repository.ts';
import { settings } from './config.ts';
import type { Migrations } from './context.ts';
import {
  covered,
  type Decision,
  folderOf,
  type Status,
  withDecision,
} from './manifest.ts';
import { type Found, readFolder } from './scan.ts';

/** What applying and declining need. */
export type Deciding = {
  readonly disk: Pick<Disk, 'list' | 'read' | 'write'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly clock: Pick<Clock, 'now'>;
  readonly migrations: Migrations;
};

/** How a migration was answered. */
export type Answered = {
  readonly number: number;
  readonly status: Exclude<Status, 'requested'>;
  readonly reason: string | null;
  /** The commit that made the change; null when nothing changed. */
  readonly commit: string | null;
  /** How the commits reached the remote: `pushed`, or why they wait for the next commit. */
  readonly synced: Exclude<CommitResult, 'locked'>;
};

/** Only a request, or one that failed and is tried again, can be answered. */
const answerable = new Set<Status | null>(['requested', 'failed']);

const literal = (path: string): string => `:(literal)${path}`;

const firstLine = (text: string): string =>
  text.trim().split('\n')[0]?.slice(0, 300) ?? '';

/** Runs git and throws when it fails. */
const must = async (
  repository: Repository,
  args: readonly string[]
): Promise<string> => {
  const ran = await repository.git(args);
  if (ran.code !== 0)
    throw new Error(`git ${args[0]} failed: ${firstLine(ran.stderr)}`);
  return ran.stdout;
};

/** One path git sees changed, and whether git tracks it. */
type Changed = { readonly path: string; readonly untracked: boolean };

/** Every changed path in the work tree, untracked files one by one. */
const changes = async (repository: Repository): Promise<readonly Changed[]> => {
  const fields = (
    await must(repository, [
      'status',
      '--porcelain=v1',
      '-z',
      '--untracked-files=all',
    ])
  ).split('\0');
  const found: Changed[] = [];
  for (let at = 0; at < fields.length; at++) {
    const field = fields[at] ?? '';
    if (field.length < 4) continue;
    const code = field.slice(0, 2);
    found.push({ path: field.slice(3), untracked: code === '??' });
    // A rename or copy is followed by the path it came from.
    if (code.includes('R') || code.includes('C')) at++;
  }
  return found;
};

/** Puts changed paths back as the last commit has them; untracked ones go. */
const restore = async (
  repository: Repository,
  changed: readonly Changed[]
): Promise<void> => {
  const tracked = changed.filter(({ untracked }) => !untracked);
  const untracked = changed.filter(({ untracked }) => untracked);
  if (tracked.length > 0)
    await must(repository, [
      'checkout',
      '-q',
      'HEAD',
      '--',
      ...tracked.map(({ path }) => literal(path)),
    ]);
  if (untracked.length > 0)
    await must(repository, [
      'clean',
      '-fq',
      '--',
      ...untracked.map(({ path }) => literal(path)),
    ]);
};

/**
 * Whether the agent edited `main.ts` before applying: its content differs
 * from the blob in the newest commit that added it, which is Macro's
 * request. Comparing with that commit, not HEAD, counts an edit the agent
 * has already committed too, and a reminder (which rewrites only the
 * manifest) never moves it.
 */
const adaptedNow = async (
  { disk, join, migrations }: Deciding,
  repository: Repository,
  folder: string
): Promise<boolean> => {
  const relative = join(settings.folder, folder, settings.main);
  const added = (
    await must(repository, [
      'log',
      '-1',
      '--diff-filter=A',
      '--format=%H',
      '--',
      literal(relative),
    ])
  ).trim();
  if (added === '') return false;
  const requested = await repository.git(['show', `${added}:${relative}`]);
  if (requested.code !== 0) return false;
  return (
    (await disk.read(join(migrations.root, relative))) !== requested.stdout
  );
};

/** The migration numbered `number`, or a throw that says why it can't be answered. */
const answerableMigration = async (
  context: Deciding,
  number: number
): Promise<Extract<Found, { kind: 'valid' }>> => {
  const folder = folderOf(number);
  const found = await readFolder(context, folder);
  if (found === undefined)
    throw new Error(
      `there is no migration ${folder}: no ${settings.folder}/${folder}/${settings.manifest}`
    );
  if (found.kind === 'invalid')
    throw new Error(
      `migration ${folder}'s manifest is invalid: ${found.error}`
    );
  if (!answerable.has(found.manifest.status))
    throw new Error(
      `migration ${folder} is ${found.manifest.status ?? 'not requested'}; only a requested or failed one can be answered`
    );
  return found;
};

/**
 * Writes the decision into the manifest and commits it with whatever else is
 * in the tree, then pulls and pushes. A pull --rebase that replays the
 * change's commit gives it a new SHA, so the manifest is corrected once to
 * the commit that carries its trailer.
 */
const record = async (
  context: Deciding,
  repository: Repository,
  found: Extract<Found, { kind: 'valid' }>,
  decision: Decision
): Promise<Answered> => {
  const { disk, join } = context;
  const manifest = join(found.path, settings.manifest);
  const message = `migration ${found.folder}: ${decision.status}`;
  await disk.write(manifest, withDecision(found.document, decision));
  const synced = await commitLocked(repository, message);
  if (synced === 'commit-failed')
    throw new Error(
      `can't commit ${found.folder}'s manifest; it stays changed`
    );
  const answered = {
    number: found.manifest.number,
    status: decision.status,
    reason: decision.reason,
    commit: decision.commit,
    synced,
  };
  if (decision.commit === null) return answered;
  const carried = await carrying(repository, found.manifest.number);
  if (carried === null || carried === decision.commit) return answered;
  await disk.write(
    manifest,
    withDecision(found.document, { ...decision, commit: carried })
  );
  return {
    ...answered,
    commit: carried,
    synced: await commitLocked(repository, message),
  };
};

/** The newest commit with the migration's trailer: the one that applied it. */
const carrying = async (
  repository: Repository,
  number: number
): Promise<string | null> =>
  (
    await must(repository, [
      'log',
      '-1',
      '--format=%H',
      `--grep=^${settings.trailer}: ${number}$`,
    ])
  ).trim() || null;

/** Whether main can be pulled: there is a remote, and the checkout is on main. */
const onMain = async (repository: Repository): Promise<boolean> =>
  (await repository.hasRemote()) &&
  (
    await repository.git(['symbolic-ref', '--short', '-q', 'HEAD'])
  ).stdout.trim() === repository.main;

/** Holds the git lock around `work`, or throws when it stays busy. */
const locked = async <Value>(
  { migrations }: Deciding,
  work: (repository: Repository) => Promise<Value>
): Promise<Value> => {
  const repository = migrations.repository();
  const held = await repository.hold(migrations.lockWaitMs);
  if (held === undefined)
    throw new Error('the git lock stayed busy; try again in a minute');
  try {
    return await work(repository);
  } finally {
    held.release();
  }
};

/** Why a run of `main.ts` failed, in a line, or undefined when it worked. */
const failure = (ran: Ran): string | undefined => {
  if (ran.code === 124) return 'apply timed out';
  if (ran.code !== 0)
    return firstLine(ran.stderr) || `apply exited ${ran.code}`;
  return undefined;
};

/**
 * Commits what was pending and pulls main, so what changes next is the
 * migration's alone, and the manifest read is the newest.
 */
const pendingFirst = async (
  repository: Repository,
  number: number
): Promise<void> => {
  const pending = await commitLocked(
    repository,
    `migration ${folderOf(number)}: commit what was pending`
  );
  if (pending === 'commit-failed')
    throw new Error(
      "can't commit the pending changes first; see the heartbeat log"
    );
};

export const apply = (
  context: Deciding,
  { number, decidedBy }: { readonly number: number; readonly decidedBy: string }
): Promise<Answered> =>
  locked(context, async (repository) => {
    await pendingFirst(repository, number);
    const found = await answerableMigration(context, number);
    const adapted = await adaptedNow(context, repository, found.folder);
    const before = new Set((await changes(repository)).map(({ path }) => path));
    const ran = await context.migrations.run(
      context.join(found.path, settings.main)
    );
    const changed = (await changes(repository)).filter(
      ({ path }) => !before.has(path)
    );
    const decided = {
      decidedAt: isoText(context.clock.now()),
      decidedBy,
    };
    const failed = failure(ran);
    const outside = changed
      .map(({ path }) => path)
      .filter((path) => !covered(found.manifest.touches, path));
    if (failed !== undefined || outside.length > 0) {
      await restore(repository, changed);
      return record(context, repository, found, {
        status: 'failed',
        ...decided,
        reason:
          failed ??
          `changed what it doesn't touch, so nothing was kept: ${outside.join(', ')}`,
        commit: null,
      });
    }
    const status = adapted ? 'adapted' : 'applied';
    if (changed.length === 0)
      return record(context, repository, found, {
        status,
        ...decided,
        reason: 'already in this shape',
        commit: null,
      });
    await must(repository, [
      'add',
      '-A',
      '--',
      ...changed.map(({ path }) => literal(path)),
    ]);
    await must(repository, [
      '-c',
      'commit.gpgsign=false',
      'commit',
      '-q',
      '-m',
      `migration ${found.folder}: ${found.manifest.title}`,
      '-m',
      `${settings.trailer}: ${found.manifest.number}`,
    ]);
    // Level with the remote before the manifest names the commit, so a
    // pull --rebase at the push rarely gives it a new SHA.
    if (await onMain(repository)) await pullMain(repository);
    const commit = await carrying(repository, found.manifest.number);
    return record(context, repository, found, {
      status,
      ...decided,
      reason: null,
      commit,
    });
  });

export const decline = (
  context: Deciding,
  {
    number,
    reason,
    decidedBy,
  }: {
    readonly number: number;
    readonly reason: string;
    readonly decidedBy: string;
  }
): Promise<Answered> =>
  locked(context, async (repository) => {
    await pendingFirst(repository, number);
    const found = await answerableMigration(context, number);
    return record(context, repository, found, {
      status: 'declined',
      decidedAt: isoText(context.clock.now()),
      decidedBy,
      reason,
      commit: null,
    });
  });
