/**
 * Brain migrations: numbered changes the runtime suggests the agent make to
 * its own repository, to keep it in step with the runtime. Each is a folder
 * of the runtime package, `.migrations/<NN>/`, with a manifest
 * (`MIGRATION.md`) and the code that makes the change (`main.ts`), so a
 * runtime update brings them. The agent decides, usually with its owner, and
 * answers through these functions, which write the brain's record of the
 * answer: its own `.migrations/<NN>/`.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { TraceSpan } from '../../agent/trace.ts';
import type { Base } from '../../context/index.ts';
import { settings } from './config.ts';
import {
  type Answered,
  apply,
  type Deciding,
  decline,
  type Refused,
  stage,
} from './decide.ts';
import { folderOf, type Status } from './manifest.ts';
import { catalogOf, type Pending, pendingNow } from './pending.ts';
import { readFolder, scan } from './scan.ts';

/** What the migrations functions are given. */
export type MigrationsContext = Deciding & Pick<Base, 'trace'>;

const numberOf = (number: number): number => {
  if (!Number.isInteger(number) || number <= 0)
    throw new Error('number is a migration number: a whole number from 1');
  return number;
};

const nonEmpty = (
  value: string | undefined,
  name: string
): string | undefined => {
  if (value !== undefined && value.trim() === '')
    throw new Error(`${name} must not be empty`);
  return value?.trim();
};

/** An answered migration, from the brain's record. */
export type Recorded = {
  readonly number: number;
  readonly title: string;
  readonly status: Status;
  readonly decidedAt: string | null;
  readonly decidedBy: string | null;
  readonly reason: string | null;
  readonly commit: string | null;
};

/**
 * Your brain migrations: `pending` ones your runtime carries and you haven't
 * answered (with `staged` when its folder is in your repository already, to
 * adapt), and `recorded` answers: `applied`, `adapted` (you edited
 * `main.ts` first), `declined` or `failed` (which you may apply again).
 * `invalid` lists folders that can't be read, with why.
 */
export const listMigrations = async (
  context: MigrationsContext
): Promise<{
  readonly pending: readonly (Pending & { readonly staged: boolean })[];
  readonly recorded: readonly Recorded[];
  readonly invalid: readonly {
    readonly folder: string;
    readonly error: string;
  }[];
}> => {
  const { migrations } = context;
  const catalog = await catalogOf(context);
  const brain = await scan(context, migrations.directory);
  const staged = new Set(
    brain.flatMap((one) =>
      one.kind === 'valid' && one.manifest.status === null
        ? [one.manifest.number]
        : []
    )
  );
  return {
    pending: (await pendingNow(context)).map((one) => ({
      ...one,
      staged: staged.has(one.number),
    })),
    recorded: brain.flatMap((one): readonly Recorded[] => {
      if (one.kind !== 'valid') return [];
      const { manifest } = one;
      const { status } = manifest;
      if (status === null) return [];
      return [
        {
          number: manifest.number,
          title: manifest.title,
          status,
          decidedAt: manifest.decidedAt,
          decidedBy: manifest.decidedBy,
          reason: manifest.reason,
          commit: manifest.commit,
        },
      ];
    }),
    invalid: [...catalog.invalid, ...brain].flatMap((one) =>
      one.kind === 'invalid' ? [{ folder: one.folder, error: one.error }] : []
    ),
  };
};

/**
 * Gathers an answer the agent made on its own, to a migration that doesn't
 * ask its owner (`ask_owner: false`), into its owner's next DM (`tell.ts`):
 * one that changed the brain, with the owner message, or a decline, with its
 * reason. One the owner was asked about, one the owner decided, one that
 * changed nothing, and a failure are not told. Says whether on the span.
 */
const tellOwner = async (
  context: MigrationsContext,
  span: TraceSpan,
  answered: Answered,
  decidedBy: string
): Promise<void> => {
  const { number, status } = answered;
  const changed =
    (status === 'applied' || status === 'adapted') && answered.commit !== null;
  const source = await readFolder(
    context,
    context.migrations.catalog,
    folderOf(number)
  );
  const manifest = source?.kind === 'valid' ? source.manifest : undefined;
  const told =
    manifest !== undefined &&
    !manifest.askOwner &&
    decidedBy === settings.agent &&
    (changed || status === 'declined');
  span.set('agent.migration.owner_told', told);
  if (!told) return;
  await context.migrations.tell.add({
    number,
    title: manifest.title,
    status,
    text:
      status === 'declined' ? (answered.reason ?? '') : manifest.ownerMessage,
  });
};

/** Records the answer on a span (the migration and how it ended) and tells the owner of one the agent decided. */
const traced = (
  context: MigrationsContext,
  name: string,
  number: number,
  decidedBy: string,
  answer: () => Promise<Answered>
): Promise<Answered> =>
  context.trace(name, async (span) => {
    span.set('agent.migration.number', number);
    const answered = await answer();
    span.set('agent.migration.status', answered.status);
    span.set('agent.migration.synced', answered.synced);
    span.set('agent.migration.restart_pending', answered.restarting);
    await tellOwner(context, span, answered, decidedBy);
    return answered;
  });

/**
 * Copy migration `number` from your runtime into your repository's
 * `.migrations/<NN>/` (its `MIGRATION.md` and `main.ts`) without running
 * it, so you can edit `main.ts` to fit your repository before you apply it.
 * Returns the folder. Staging one already there changes nothing.
 */
export const stageMigration = (
  context: MigrationsContext,
  input: { readonly number: number }
): Promise<{ readonly path: string; readonly staged: boolean }> =>
  stage(context, { number: numberOf(input.number) });

/**
 * Apply migration `number`: run your repository's copy of its `main.ts`
 * (staged first if you didn't), commit the change as "migration NN:
 * <title>", record the outcome in `.migrations/<NN>/MIGRATION.md` and push.
 *
 * A pending or failed migration can be applied. The outcome is `adapted`
 * when your `main.ts` differs from the runtime's. A run that throws, times
 * out, or changes anything outside the manifest's `touches` is undone and
 * recorded as `failed`, with why. When your owner decided, give their Macro
 * user id as `decidedBy`; otherwise it is you, `agent`.
 *
 * When you have uncommitted changes in a file it touches, it doesn't run:
 * `refused: 'uncommitted-changes'` names the `files`. Commit them (git's
 * `commit`) or undo them, then apply it again; nothing was recorded.
 *
 * When it doesn't ask your owner and you decided it yourself (no
 * `decidedBy`), your owner gets a DM with its owner message once it changed
 * your repository: don't send one too.
 *
 * An answer is a commit outside `state/`, so you restart onto it once
 * nothing runs (`restarting`), as onto a landing: until then you run the
 * behavior you started with, and runtime updates wait.
 */
export const applyMigration = (
  context: MigrationsContext,
  input: { readonly number: number; readonly decidedBy?: string }
): Promise<Answered | Refused> => {
  const number = numberOf(input.number);
  const decidedBy = nonEmpty(input.decidedBy, 'decidedBy') ?? settings.agent;
  return context.trace('agent.migration.apply', async (span) => {
    span.set('agent.migration.number', number);
    const answered = await apply(context, { number, decidedBy });
    if ('refused' in answered) {
      span.set('agent.migration.refused', answered.refused);
      span.set('agent.migration.refused_files', answered.files.length);
      return answered;
    }
    span.set('agent.migration.status', answered.status);
    span.set('agent.migration.synced', answered.synced);
    span.set('agent.migration.restart_pending', answered.restarting);
    await tellOwner(context, span, answered, decidedBy);
    return answered;
  });
};

/**
 * Decline migration `number`, saying why (`reason`): when it would undo
 * something your owner wants, or doesn't fit your repository. Records it in
 * `.migrations/<NN>/MIGRATION.md` and pushes; nothing else changes. When
 * your owner decided, give their Macro user id as `decidedBy`; when it
 * doesn't ask your owner and you decided yourself, your owner gets a DM
 * with your reason.
 */
export const declineMigration = (
  context: MigrationsContext,
  input: {
    readonly number: number;
    readonly reason: string;
    readonly decidedBy?: string;
  }
): Promise<Answered> => {
  const number = numberOf(input.number);
  const reason = nonEmpty(input.reason, 'reason') ?? '';
  const decidedBy = nonEmpty(input.decidedBy, 'decidedBy') ?? settings.agent;
  return traced(context, 'agent.migration.decline', number, decidedBy, () =>
    decline(context, { number, reason, decidedBy })
  );
};

export const migrationsModule = module({
  name: 'migrations',
  summary:
    'Brain migrations your runtime suggests for your repository: list them, stage one to adapt it, apply it, or decline it.',
  file: import.meta.path,
  functions: {
    listMigrations,
    stageMigration,
    applyMigration,
    declineMigration,
  },
});

export const migrationsCapabilities =
  behavior<MigrationsContext>().capability(migrationsModule);
