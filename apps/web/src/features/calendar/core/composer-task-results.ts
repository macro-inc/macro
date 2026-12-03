import { matchesTokenSubsequences } from '@core/util/string';

type ResultTask = { id: string; title: string; closed: boolean };

/** How many tasks the composer's Task tab lists at once. */
export const COMPOSER_TASK_LIMIT = 8;

/**
 * The tasks the composer's Task tab offers for typed text: my open tasks whose
 * titles match, in their soonest-due order, then the other open tasks the
 * app's task search found, each task once.
 */
export function composerTaskResults<T extends ResultTask>(
  mine: readonly T[],
  found: readonly T[],
  query: string,
  limit = COMPOSER_TASK_LIMIT
): T[] {
  const text = query.trim();
  const results: T[] = [];
  const seen = new Set<string>();
  const offer = (task: T) => {
    if (results.length >= limit || task.closed || seen.has(task.id)) return;
    if (text && !matchesTokenSubsequences(task.title, text)) return;
    seen.add(task.id);
    results.push(task);
  };
  for (const task of mine) offer(task);
  if (text) for (const task of found) offer(task);
  return results;
}
