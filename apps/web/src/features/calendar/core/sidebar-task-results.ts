import { matchesTokenSubsequences } from '@core/util/string';

type ResultTask = { id: string; title: string };

/**
 * The tasks the sidebar's task picker lists: its suggestions, and once text
 * is typed, the suggestions whose titles match it (the composer Task tab's
 * matching), in their order, then the other tasks the search found, each
 * task once. Search rows kept from an earlier query (`foundIsCurrent`
 * false) list only while they match the text too, as Quick Access keeps a
 * pending search's rows.
 */
export function sidebarTaskResults<T extends ResultTask>(
  suggested: readonly T[],
  found: readonly T[],
  query: string,
  foundIsCurrent: boolean
): T[] {
  const text = query.trim();
  if (!text) return [...suggested];
  const matches = (task: T) => matchesTokenSubsequences(task.title, text);
  const results: T[] = [];
  const seen = new Set<string>();
  const offer = (task: T) => {
    if (seen.has(task.id)) return;
    seen.add(task.id);
    results.push(task);
  };
  for (const task of suggested) if (matches(task)) offer(task);
  for (const task of found) if (foundIsCurrent || matches(task)) offer(task);
  return results;
}
