import type { FlagPigFlags } from '@app/lib/feature-flags/flagpig-overrides';
import type { FlagEntry } from '@core/constant/featureFlags';
import { z } from 'zod';

const flagRowSchema = z.object({
  /** The PostHog key of a remote flag, the env name of an env-only flag. */
  id: z.string(),
  kind: z.enum(['remote', 'env']),
  /** What the flag reads as on this page. */
  value: z.boolean(),
  /**
   * What decided `value`: a flagPig `override`, `feature-flags.json`'s
   * `declared` local value, the last answer of a `flagpig` that no longer
   * answers, `posthog`, an env-only flag's `env` value or `default`.
   * `unanswered` is a remote flag the source has no answer for, which reads
   * off.
   */
  origin: z.enum([
    'override',
    'declared',
    'flagpig',
    'posthog',
    'env',
    'default',
    'unanswered',
  ]),
  /** flagPig's declared `local` value. */
  declared: z.boolean().optional(),
  /**
   * The override saved in `feature-flags.json.local`, `null` when none is;
   * absent without a flagPig to ask.
   */
  saved: z.boolean().nullable().optional(),
  /** Whether this page can override it: a remote flag on a reachable flagPig. */
  overridable: z.boolean(),
});

/** The `flags` source's snapshot. The tab parses it: it can come from a capture file. */
export const flagsSnapshotSchema = z.object({
  /** Where this page's remote flags come from. */
  source: z.enum(['flagpig', 'posthog']),
  /** Whether overrides can be changed from here: flagPig answers. */
  writable: z.boolean(),
  /** Whether flagPig serves overrides its file doesn't hold yet. */
  unsaved: z.boolean(),
  /** The overrides file, on the stack's machine. */
  file: z.string().optional(),
  /** Why overrides can't be changed here, or what is wrong with the file. */
  note: z.string().optional(),
  flags: z.array(flagRowSchema),
});

export type FlagRow = z.infer<typeof flagRowSchema>;
export type FlagsSnapshot = z.infer<typeof flagsSnapshotSchema>;

/** The override a row has now (`null`: none), for its On/Off/None control. */
export function rowOverride(row: FlagRow): boolean | null {
  return row.origin === 'override' ? row.value : null;
}

/** Whether a row's override differs from the one saved in the file. */
export function rowUnsaved(row: FlagRow): boolean {
  return row.saved !== undefined && rowOverride(row) !== row.saved;
}

/** An env-only flag: its `VITE_<env>` value, else its default (off without one). */
function envRow(entry: FlagEntry): FlagRow {
  const fromEnv = entry.envOverride !== undefined;
  return {
    id: entry.id,
    kind: 'env',
    value: entry.envOverride ?? entry.default ?? false,
    origin: fromEnv ? 'env' : 'default',
    overridable: false,
  };
}

const NOT_LOCAL =
  'Read only: overrides exist only on a local stack, in its flagPig (feature-flags.json.local).';

/**
 * The snapshot for a page: with an answer from flagPig (`flagPig`), every
 * declared flag as flagPig serves it, overridable; otherwise the page's
 * defined flags as its source (`answer`) reads them, read only. Env-only
 * flags come from `entries` either way and take no override.
 */
export function flagsSnapshot<Entry extends FlagEntry>(input: {
  source: 'flagpig' | 'posthog';
  entries: readonly Entry[];
  /** The source's answer for a remote flag, read without an exposure. */
  answer: (entry: Entry) => boolean | undefined;
  /** flagPig's detail, or why it could not be read. */
  flagPig?: FlagPigFlags | { error: string };
}): FlagsSnapshot {
  const envRows = input.entries
    .filter((entry) => entry.kind === 'env')
    .map(envRow);

  const detail = input.flagPig;
  if (input.source === 'flagpig' && detail && 'flags' in detail) {
    const remote = Object.entries(detail.flags).map(
      ([id, flag]): FlagRow => ({
        id,
        kind: 'remote',
        value: flag.enabled,
        origin: flag.source,
        declared: flag.local,
        saved: flag.saved ?? null,
        overridable: true,
      })
    );
    return {
      source: 'flagpig',
      writable: true,
      unsaved: detail.unsaved,
      file: detail.file,
      ...(detail.error
        ? { note: `flagPig refused the overrides file: ${detail.error}` }
        : {}),
      flags: [...remote, ...envRows],
    };
  }

  const remote = input.entries
    .filter((entry) => entry.kind === 'remote')
    .map((entry): FlagRow => {
      const answer = input.answer(entry);
      const answered = input.source === 'flagpig' ? 'flagpig' : 'posthog';
      return {
        id: entry.id,
        kind: 'remote',
        value: answer ?? false,
        origin: answer === undefined ? 'unanswered' : answered,
        overridable: false,
      };
    });
  const note =
    input.source === 'posthog'
      ? NOT_LOCAL
      : `flagPig is not answering, so overrides can't change: ${detail && 'error' in detail ? detail.error : 'no flagPig host'}`;
  return {
    source: input.source,
    writable: false,
    unsaved: false,
    note,
    flags: [...remote, ...envRows],
  };
}
