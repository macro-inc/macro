/**
 * Brain migrations: numbered changes Macro asks the agent to make to its own
 * repository, to keep it in step with its runtime. Each is a folder,
 * `.migrations/<NN>/`, with a manifest (`MIGRATION.md`) and the code that
 * makes the change (`main.ts`). Macro only commits the request; the agent
 * decides, usually with its owner, and answers through these functions,
 * which are the only writers of a manifest's state.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '../../context/index.ts';
import { settings } from './config.ts';
import { type Answered, apply, type Deciding, decline } from './decide.ts';
import type { Status } from './manifest.ts';
import { scan } from './scan.ts';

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

/** One migration as `listMigrations` shows it. */
export type Listed =
  | {
      readonly number: number;
      readonly title: string;
      readonly why: string;
      readonly touches: readonly string[];
      readonly askOwner: boolean;
      readonly status: Status | null;
      readonly requestedAt: string | null;
      readonly decidedAt: string | null;
      readonly decidedBy: string | null;
      readonly reason: string | null;
      readonly commit: string | null;
    }
  | { readonly folder: string; readonly invalid: string };

/**
 * The migrations in your repository, in number order, with where each
 * stands: `requested` (waiting for your answer), `applied`, `adapted` (you
 * edited `main.ts` first), `declined` or `failed`. A manifest that can't be
 * read is listed with why.
 */
export const listMigrations = async (
  context: MigrationsContext
): Promise<readonly Listed[]> =>
  (await scan(context)).map((found): Listed => {
    if (found.kind === 'invalid')
      return { folder: found.folder, invalid: found.error };
    const { manifest } = found;
    return {
      number: manifest.number,
      title: manifest.title,
      why: manifest.why,
      touches: manifest.touches,
      askOwner: manifest.askOwner,
      status: manifest.status,
      requestedAt: manifest.requestedAt,
      decidedAt: manifest.decidedAt,
      decidedBy: manifest.decidedBy,
      reason: manifest.reason,
      commit: manifest.commit,
    };
  });

/** Records the answer on a span: the migration and how it ended. */
const traced = (
  context: MigrationsContext,
  name: string,
  number: number,
  answer: () => Promise<Answered>
): Promise<Answered> =>
  context.trace(name, async (span) => {
    span.set('agent.migration.number', number);
    const answered = await answer();
    span.set('agent.migration.status', answered.status);
    span.set('agent.migration.synced', answered.synced);
    return answered;
  });

/**
 * Apply migration `number`: run its `main.ts` on your repository and commit
 * the change as "migration NN: <title>", then record the outcome in its
 * manifest and push.
 *
 * Only a `requested` or `failed` migration can be applied. Read `main.ts`
 * first; if your repository differs from what it expects, edit it, and the
 * outcome is `adapted`. A run that throws, times out, or changes anything
 * outside the manifest's `touches` is undone and recorded as `failed`, with
 * why. When your owner decided, give their Macro user id as `decidedBy`;
 * otherwise it is you, `agent`.
 */
export const applyMigration = (
  context: MigrationsContext,
  input: { readonly number: number; readonly decidedBy?: string }
): Promise<Answered> => {
  const number = numberOf(input.number);
  const decidedBy = nonEmpty(input.decidedBy, 'decidedBy') ?? settings.agent;
  return traced(context, 'agent.migration.apply', number, () =>
    apply(context, { number, decidedBy })
  );
};

/**
 * Decline migration `number`, saying why (`reason`): when it would undo
 * something your owner wants, or doesn't fit your repository. Records it in
 * the manifest and pushes; nothing else changes. When your owner decided,
 * give their Macro user id as `decidedBy`.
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
  return traced(context, 'agent.migration.decline', number, () =>
    decline(context, { number, reason, decidedBy })
  );
};

export const migrationsModule = module({
  name: 'migrations',
  summary:
    'Brain migrations Macro asked you to make to your repository: list them, apply one, or decline it.',
  file: import.meta.path,
  functions: { listMigrations, applyMigration, declineMigration },
});

export const migrationsCapabilities =
  behavior<MigrationsContext>().capability(migrationsModule);
