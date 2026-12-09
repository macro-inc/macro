import type { FlagEntry } from '@core/constant/featureFlags';
import { z } from 'zod';

const flagRowSchema = z.object({
  /** The PostHog key of a remote flag, the env name of an env-only flag. */
  id: z.string(),
  kind: z.enum(['remote', 'env']),
  /** What the flag reads as on this page. */
  value: z.boolean(),
  /**
   * What decided `value`. `unanswered` is a remote flag that PostHog has no
   * answer for, which reads off.
   */
  origin: z.enum(['override', 'env', 'default', 'posthog', 'unanswered']),
  /** PostHog's answer, when it has one. */
  posthog: z.boolean().optional(),
  /**
   * The stored override, when it differs from the one this page loaded with:
   * it applies after a reload. `null` when none is stored.
   */
  stored: z.boolean().nullable().optional(),
  /** False for a flag that takes no local override. */
  overridable: z.boolean(),
});

/** The `flags` source's snapshot. The tab parses it: it can come from a capture file. */
export const flagsSnapshotSchema = z.object({ flags: z.array(flagRowSchema) });

export type FlagRow = z.infer<typeof flagRowSchema>;

/**
 * One flag's row: `posthog` is PostHog's answer for its key, `stored` the
 * override map now in storage.
 */
export function flagRow(
  entry: FlagEntry,
  posthog: boolean | undefined,
  stored: Record<string, boolean>
): FlagRow {
  // The order `defineFlag` and the flag readers decide in.
  const decided = (
    [
      ['override', entry.localOverride],
      ['env', entry.envOverride],
      // An env-only flag without a default is off.
      ['default', entry.default ?? (entry.kind === 'env' ? false : undefined)],
      ['posthog', posthog],
    ] as const
  ).find(([, value]) => value !== undefined);

  const row: FlagRow = {
    id: entry.id,
    kind: entry.kind,
    value: decided?.[1] ?? false,
    origin: decided?.[0] ?? 'unanswered',
    overridable: entry.overridable,
  };
  if (posthog !== undefined) row.posthog = posthog;

  const storedOverride =
    entry.overridable && Object.hasOwn(stored, entry.id)
      ? stored[entry.id]
      : undefined;
  if (storedOverride !== entry.localOverride)
    row.stored = storedOverride ?? null;
  return row;
}
