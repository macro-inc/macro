/**
 * Staging, applying and declining a migration in the brain: the work behind
 * `stageMigration`, `applyMigration` and `declineMigration`.
 *
 * Staging copies the runtime's folder (`MIGRATION.md` and `main.ts`, never
 * `test/`) into the brain's `.migrations/<NN>/`, so the agent can adapt
 * `main.ts` before it runs. Applying and declining stage first when the
 * agent didn't, and hold the git lock from start to push, so no commit or
 * pull of the agent's own runs in between.
 *
 * Applying commits the library's own pending records and pulls main first,
 * and refuses while the agent has uncommitted changes in what the migration
 * touches (the agent commits its own work), so what changes when the
 * brain's `main.ts` runs is the migration's alone; a change outside its
 * `touches` (or under `.migrations/`, or the secrets file) is put back and
 * the migration fails.
 * The change is one commit, "migration NN: <title>" with a
 * `Macro-Migration: N` trailer; the answer is written into the brain's
 * manifest (the record Macro indexes) and committed after it, with the
 * `main.ts` that ran; then main is pulled and pushed.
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
  type Document,
  folderOf,
  type Status,
  withDecision,
} from './manifest.ts';
import { readFolder, type Valid } from './scan.ts';

/** What staging, applying and declining need. */
export type Deciding = {
  readonly disk: Pick<Disk, 'list' | 'read' | 'write'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly clock: Pick<Clock, 'now'>;
  readonly migrations: Migrations;
};

/** How a migration was answered, as its record says. */
type Recorded = {
  readonly number: number;
  readonly status: Status;
  readonly reason: string | null;
  /** The commit that made the change; null when nothing changed. */
  readonly commit: string | null;
  /** How the commits reached the remote: `pushed`, or why they wait for the next commit. */
  readonly synced: Exclude<CommitResult, 'locked'>;
};

/** How a migration was answered. */
export type Answered = Recorded & {
  /**
   * Whether the agent restarts onto the answer once nothing runs: it
   * committed outside `state/`, and a runtime update refuses while the
   * behavior the agent runs differs from HEAD.
   */
  readonly restarting: boolean;
};

/**
 * An apply that didn't run: the agent has uncommitted changes in `files`,
 * which the migration touches. They are its own to commit (git's `commit`)
 * or undo first; nothing is recorded, so it can apply again after.
 */
export type Refused = {
  readonly number: number;
  readonly refused: 'uncommitted-changes';
  readonly files: readonly string[];
  readonly reason: string;
};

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

/** A migration's two places: the runtime's source, and the brain's copy if there is one. */
type Places = {
  readonly source: Valid;
  /** The brain's copy: staged (no status) or a record. */
  readonly brain: Valid | undefined;
  /** The brain's folder for it. */
  readonly folder: string;
};

/** The migration numbered `number` in the runtime and the brain, or a throw that says why there is none. */
const placesOf = async (context: Deciding, number: number): Promise<Places> => {
  const { migrations } = context;
  const name = folderOf(number);
  const source = await readFolder(context, migrations.catalog, name);
  if (source === undefined)
    throw new Error(
      `this runtime carries no migration ${name}: listMigrations shows the ones it does`
    );
  if (source.kind === 'invalid')
    throw new Error(`migration ${name}'s manifest is invalid: ${source.error}`);
  const brain = await readFolder(context, migrations.directory, name);
  if (brain?.kind === 'invalid')
    throw new Error(
      `your copy of migration ${name} is invalid (${brain.error}); remove ${settings.folder}/${name}/${settings.manifest} to stage it again`
    );
  return {
    source,
    brain,
    folder: context.join(migrations.directory, name),
  };
};

/** Pending (no record yet) or failed, and so answerable; a throw otherwise. */
const answerable = (places: Places): void => {
  const status = places.brain?.manifest.status ?? null;
  if (status !== null && status !== 'failed')
    throw new Error(
      `migration ${folderOf(places.source.manifest.number)} is already ${status}; only a pending or failed one can be answered`
    );
};

/** Copies the runtime's manifest and `main.ts` into the brain, each only where the brain has none. */
const copyIn = async (
  { disk, join }: Deciding,
  places: Places
): Promise<boolean> => {
  let copied = false;
  for (const file of [settings.manifest, settings.main]) {
    const target = join(places.folder, file);
    if ((await disk.read(target)) !== undefined) continue;
    const text = await disk.read(join(places.source.path, file));
    if (text === undefined)
      throw new Error(`the runtime's migration has no ${file}`);
    await disk.write(target, text);
    copied = true;
  }
  return copied;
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

/**
 * Writes the answer into the brain's manifest and commits it with whatever
 * else is in the tree, then pulls and pushes. A pull --rebase that replays
 * the change's commit gives it a new SHA, so the record is corrected once to
 * the commit that carries its trailer.
 */
const record = async (
  context: Deciding,
  repository: Repository,
  places: Places,
  document: Document,
  decision: Decision
): Promise<Recorded> => {
  const { disk, join } = context;
  const { number } = places.source.manifest;
  const manifest = join(places.folder, settings.manifest);
  const message = `migration ${folderOf(number)}: ${decision.status}`;
  await disk.write(manifest, withDecision(document, decision));
  const synced = await commitLocked(repository, message);
  if (synced === 'commit-failed')
    throw new Error(
      `can't commit migration ${folderOf(number)}'s record; it stays changed`
    );
  const answered = {
    number,
    status: decision.status,
    reason: decision.reason,
    commit: decision.commit,
    synced,
  };
  if (decision.commit === null) return answered;
  const carried = await carrying(repository, number);
  if (carried === null || carried === decision.commit) return answered;
  await disk.write(
    manifest,
    withDecision(document, { ...decision, commit: carried })
  );
  return {
    ...answered,
    commit: carried,
    synced: await commitLocked(repository, message),
  };
};

const head = async (repository: Repository): Promise<string> =>
  (await must(repository, ['rev-parse', 'HEAD'])).trim();

/**
 * Holds the git lock around an answer, and says what HEAD it left when the
 * answer moved HEAD.
 */
const answering = <Value>(
  context: Deciding,
  work: (repository: Repository) => Promise<Value>
): Promise<{ readonly value: Value; readonly moved: string | undefined }> =>
  locked(context, async (repository) => {
    const before = await head(repository);
    const value = await work(repository);
    const after = await head(repository);
    return { value, moved: after === before ? undefined : after };
  });

/**
 * Once the git lock is free again, records the restart onto what an answer
 * committed as pending, as a landing does (the heartbeat's
 * `restartPending`): the agent restarts once nothing runs.
 */
const restartOnto = async (
  { migrations }: Deciding,
  recorded: Recorded,
  moved: string | undefined
): Promise<Answered> => {
  if (moved === undefined || migrations.restartPending === undefined)
    return { ...recorded, restarting: false };
  await migrations.restartPending({
    sha: moved,
    branch: migrations.repository().main,
  });
  return { ...recorded, restarting: true };
};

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
 * Commits the library's pending records and pulls main, so what is read
 * next is the newest.
 */
const pendingFirst = async (
  repository: Repository,
  number: number
): Promise<void> => {
  const pending = await commitLocked(
    repository,
    `migration ${folderOf(number)}: the library's records first`
  );
  if (pending === 'commit-failed')
    throw new Error(
      "can't commit the library's pending records first; see the heartbeat log"
    );
};

/** The paths the migration touches that the agent has uncommitted changes in: its own to commit first. */
const touchedDirty = async (
  repository: Repository,
  touches: readonly string[]
): Promise<readonly string[]> =>
  (await changes(repository))
    .map(({ path }) => path)
    .filter((path) => covered(touches, path));

/** The manifest the record is written into: the brain's copy, or the runtime's when it has none. */
const documentOf = (places: Places): Document =>
  (places.brain ?? places.source).document;

export const stage = async (
  context: Deciding,
  { number }: { readonly number: number }
): Promise<{ readonly path: string; readonly staged: boolean }> => {
  const places = await placesOf(context, number);
  answerable(places);
  const staged = await copyIn(context, places);
  return { path: places.folder, staged };
};

export const apply = async (
  context: Deciding,
  { number, decidedBy }: { readonly number: number; readonly decidedBy: string }
): Promise<Answered | Refused> => {
  const { value, moved } = await answering(
    context,
    async (repository): Promise<Recorded | Refused> => {
      await pendingFirst(repository, number);
      const { disk, join, migrations } = context;
      const places = await placesOf(context, number);
      answerable(places);
      const dirty = await touchedDirty(
        repository,
        places.source.manifest.touches
      );
      if (dirty.length > 0)
        return {
          number,
          refused: 'uncommitted-changes',
          files: dirty,
          reason: `commit or undo your changes to ${dirty.join(', ')} first (git's commit), then apply it`,
        };
      await copyIn(context, places);
      const document = documentOf(places);
      const main = join(places.folder, settings.main);
      // Adapted: the brain's main.ts is not the runtime's.
      const adapted =
        (await disk.read(main)) !==
        (await disk.read(join(places.source.path, settings.main)));
      // The copies just made are not the migration's change.
      const before = new Set(
        (await changes(repository)).map(({ path }) => path)
      );
      const ran = await migrations.run(main);
      const changed = (await changes(repository)).filter(
        ({ path }) => !before.has(path)
      );
      const decided = { decidedAt: isoText(context.clock.now()), decidedBy };
      const failed = failure(ran);
      const { touches, title } = places.source.manifest;
      const outside = changed
        .map(({ path }) => path)
        .filter((path) => !covered(touches, path));
      if (failed !== undefined || outside.length > 0) {
        await restore(repository, changed);
        return record(context, repository, places, document, {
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
        return record(context, repository, places, document, {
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
        `migration ${folderOf(number)}: ${title}`,
        '-m',
        `${settings.trailer}: ${number}`,
      ]);
      // Level with the remote before the record names the commit, so a
      // pull --rebase at the push rarely gives it a new SHA.
      if (await onMain(repository)) await pullMain(repository);
      return record(context, repository, places, document, {
        status,
        ...decided,
        reason: null,
        commit: await carrying(repository, number),
      });
    }
  );
  return 'refused' in value ? value : restartOnto(context, value, moved);
};

export const decline = async (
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
): Promise<Answered> => {
  const { value, moved } = await answering(context, async (repository) => {
    await pendingFirst(repository, number);
    const places = await placesOf(context, number);
    answerable(places);
    await copyIn(context, places);
    return record(context, repository, places, documentOf(places), {
      status: 'declined',
      decidedAt: isoText(context.clock.now()),
      decidedBy,
      reason,
      commit: null,
    });
  });
  return restartOnto(context, value, moved);
};
