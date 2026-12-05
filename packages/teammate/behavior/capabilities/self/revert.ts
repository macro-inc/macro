/**
 * Reverting a self change when the teammate's team asks for it from its
 * Activity tab. Only the owner's request counts, only for a change that
 * landed and isn't reverted yet; a change whose files moved on since is
 * left for the teammate to settle. Pure: it decides, `index.ts` acts.
 */
import { fill } from '../../prompt/fill.ts';
import type { FileChange, RevertRequest } from './activity.ts';
import type { SelfChange } from './changes.ts';
import pending from './revert-pending.md' with { type: 'text' };
import reverted from './reverted.md' with { type: 'text' };

export type Revert = {
  readonly change: string;
  readonly by: string;
  readonly why: string;
  readonly files: readonly FileChange[];
};

/** The landed changes the owner asked to revert, that nothing has acted on yet. */
export const toRevert = (
  requests: readonly RevertRequest[],
  changes: readonly SelfChange[],
  owner: string
): readonly Revert[] => {
  const mine = owner.toLowerCase();
  const seen = new Set<string>();
  return requests.flatMap((request) => {
    if (request.by.toLowerCase() !== mine || seen.has(request.change))
      return [];
    seen.add(request.change);
    const lines = changes.filter((line) => line.change === request.change);
    if (lines.length === 0) return [];
    if (lines.some((line) => line.outcome !== 'applied')) return [];
    return [
      {
        change: request.change,
        by: request.by,
        why: lines[0]?.why ?? '',
        files: lines.map((line) => ({
          path: line.target,
          before: line.before ?? null,
          after: line.after ?? null,
        })),
      },
    ];
  });
};

/** Files whose content isn't what the change left: a later change touched them, so a plain revert would undo it too. */
export const movedOn = (
  revert: Revert,
  current: Readonly<Record<string, string | null>>
): readonly string[] =>
  revert.files.flatMap((file) =>
    (current[file.path] ?? null) === file.after ? [] : [file.path]
  );

const filesOf = (revert: Revert): string =>
  revert.files.map((file) => file.path).join(', ');

/** What the teammate is woken with once its owner's revert landed. */
export const revertedWake = (revert: Revert): string =>
  fill(reverted, { files: filesOf(revert), why: revert.why });

/** What the teammate is woken with when a revert can't be done plainly. */
export const pendingWake = (revert: Revert, moved: readonly string[]): string =>
  fill(pending, {
    files: filesOf(revert),
    why: revert.why,
    moved: moved.join(', '),
  });
