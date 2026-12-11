/** Whether `text` holds every word of `search`, in any order. */
export function matchesEveryWord(text: string, search: string): boolean {
  const query = search.trim().toLowerCase();
  if (!query) return true;
  const haystack = text.toLowerCase();
  return query.split(/\s+/).every((word) => haystack.includes(word));
}

/** Search the visible title and supporting text of an associated record. */
export function recordItemMatchesSearch(
  entity: { name: string; snippet?: unknown; summary?: unknown },
  search: string
): boolean {
  const text = [
    entity.name,
    'snippet' in entity ? entity.snippet : undefined,
    'summary' in entity ? entity.summary : undefined,
  ]
    .filter((value): value is string => typeof value === 'string')
    .join(' ');
  return matchesEveryWord(text, search);
}
