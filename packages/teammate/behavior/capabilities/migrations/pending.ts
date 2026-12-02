/**
 * Which migrations are pending, and when that is worth a wake. A migration
 * is pending while the runtime carries it and the brain has no record of an
 * answer (a staged copy is not one). A failed one is recorded: it is the
 * agent's to retry, and isn't raised again.
 *
 * The check runs at boot (every runtime update restarts the agent) and once
 * a day. It raises one `migrationsAvailable` with everything pending, but
 * only when something is due: a migration the owner should be asked about
 * now (never asked, or last asked a week ago), or one the agent decides
 * itself that wasn't raised in the last day. So the daily check never has
 * the agent ask its owner daily.
 */

import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';
import { askAgainAfter, raiseAgainAfter } from './config.ts';
import type { Migrations } from './context.ts';
import { folderOf } from './manifest.ts';
import { readFolder, scan, type Valid } from './scan.ts';

/** One pending migration, as the wake is told about it. */
export type Pending = {
  readonly number: number;
  readonly title: string;
  readonly why: string;
  /** The message the migration suggests for the owner. */
  readonly ownerMessage: string;
  readonly askOwner: boolean;
  readonly touches: readonly string[];
  /** Whether a git revert of its commit undoes it. */
  readonly reversible: boolean;
  /** The migration's folder in the runtime package. */
  readonly path: string;
  /** When the owner was last asked about it. */
  readonly askedOwnerAt?: string;
  /** Whether to ask the owner in this wake. */
  readonly askOwnerNow: boolean;
};

/** The event: everything pending. */
export type Available = { readonly pending: readonly Pending[] };

/** Per migration number: when it was last raised, and when the owner was last asked. */
export const Notes = z.record(
  z.string(),
  z.object({
    raisedAt: z.string().optional(),
    askedOwnerAt: z.string().optional(),
  })
);
export type Notes = z.infer<typeof Notes>;

const atLeast = (
  since: string | undefined,
  now: Temporal.Instant,
  after: Temporal.Duration
): boolean =>
  since === undefined ||
  now.since(Temporal.Instant.from(since)).total('seconds') >=
    after.total('seconds');

/** The pending migrations among `catalog`, given which numbers the brain has answered. */
export const pendingOf = ({
  catalog,
  answered,
  notes,
  now,
}: {
  readonly catalog: readonly Valid[];
  readonly answered: ReadonlySet<number>;
  readonly notes: Notes;
  readonly now: Temporal.Instant;
}): readonly Pending[] =>
  catalog
    .filter(({ manifest }) => !answered.has(manifest.number))
    .map(({ manifest, path }): Pending => {
      const asked = notes[String(manifest.number)]?.askedOwnerAt;
      return {
        number: manifest.number,
        title: manifest.title,
        why: manifest.why,
        ownerMessage: manifest.ownerMessage,
        askOwner: manifest.askOwner,
        touches: manifest.touches,
        reversible: manifest.reversible,
        path,
        ...(asked === undefined ? {} : { askedOwnerAt: asked }),
        askOwnerNow: manifest.askOwner && atLeast(asked, now, askAgainAfter),
      };
    });

/** Whether any of `pending` is worth a wake now. */
export const due = (
  pending: readonly Pending[],
  notes: Notes,
  now: Temporal.Instant
): boolean =>
  pending.some((one) =>
    one.askOwner
      ? one.askOwnerNow
      : atLeast(notes[String(one.number)]?.raisedAt, now, raiseAgainAfter)
  );

/** The notes once `pending` is raised at `now`: all raised, and the ones asked about now asked. */
export const raised = (
  notes: Notes,
  pending: readonly Pending[],
  now: Temporal.Instant
): Notes => {
  const at = isoText(now);
  return {
    ...notes,
    ...Object.fromEntries(
      pending.map((one) => [
        String(one.number),
        {
          ...notes[String(one.number)],
          raisedAt: at,
          ...(one.askOwnerNow ? { askedOwnerAt: at } : {}),
        },
      ])
    ),
  };
};

/** What working out the pending migrations reads. */
export type Checks = {
  readonly disk: Pick<Disk, 'list' | 'read' | 'write'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly clock: Pick<Clock, 'now'>;
  readonly migrations: Pick<Migrations, 'catalog' | 'directory' | 'notes'>;
};

/** The runtime's valid migrations, and those it carries that can't be read. */
export const catalogOf = async (context: Checks) => {
  const found = await scan(context, context.migrations.catalog);
  return {
    valid: found.flatMap((one) => (one.kind === 'valid' ? [one] : [])),
    invalid: found.flatMap((one) => (one.kind === 'invalid' ? [one] : [])),
  };
};

/** The brain's record of a migration: its folder, when its manifest carries a status. */
export const recordOf = async (
  context: Checks,
  number: number
): Promise<Valid | undefined> => {
  const found = await readFolder(
    context,
    context.migrations.directory,
    folderOf(number)
  );
  return found?.kind === 'valid' && found.manifest.status !== null
    ? found
    : undefined;
};

export const readNotes = async (context: Checks): Promise<Notes> =>
  (await readJson(context.disk, context.migrations.notes, Notes)) ?? {};

/** Everything pending now, by the runtime's catalog and the brain's records. */
export const pendingNow = async (
  context: Checks
): Promise<readonly Pending[]> => {
  const { valid } = await catalogOf(context);
  const records = await Promise.all(
    valid.map(({ manifest }) => recordOf(context, manifest.number))
  );
  const answered = new Set(
    records.flatMap((record) =>
      record === undefined ? [] : [record.manifest.number]
    )
  );
  return pendingOf({
    catalog: valid,
    answered,
    notes: await readNotes(context),
    now: context.clock.now(),
  });
};

/**
 * Looks for pending migrations and raises them when something is due,
 * noting first when each was raised and asked about, so a check that comes
 * soon after never raises the same again. Returns what was raised.
 */
export const check = async (
  context: Checks & { readonly migrations: Pick<Migrations, 'raise'> }
): Promise<Available | undefined> => {
  const pending = await pendingNow(context);
  const notes = await readNotes(context);
  const now = context.clock.now();
  if (!due(pending, notes, now)) return undefined;
  await writeJson(
    context.disk,
    context.migrations.notes,
    raised(notes, pending, now)
  );
  const available = { pending };
  context.migrations.raise(available);
  return available;
};
