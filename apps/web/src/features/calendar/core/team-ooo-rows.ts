/** What grouping reads from one teammate absence occurrence. */
export interface TeamOooOccurrence {
  /** The occurrence's own id, unique in the list. */
  id: string;
  ownerId: string;
  eventId: string;
  /** Whether the event carries a recurrence rule. */
  recurring: boolean;
}

/** One row of the team out-of-office list. */
export interface TeamOooRow<T extends TeamOooOccurrence> {
  key: string;
  /** The occurrence the row shows and opens: a series' soonest one. */
  next: T;
  /** Whether the row stands for every occurrence of a repeating series. */
  repeats: boolean;
}

const seriesKey = (occurrence: TeamOooOccurrence) =>
  JSON.stringify([occurrence.ownerId, occurrence.eventId]);

/**
 * One row per repeating series, at its soonest occurrence, and one per other
 * absence, in the order the occurrences come (soonest first). Without a rule
 * (a server older than the field) every occurrence keeps its own row.
 */
export function teamOooRows<T extends TeamOooOccurrence>(
  occurrences: readonly T[]
): TeamOooRow<T>[] {
  const rows: TeamOooRow<T>[] = [];
  const seen = new Set<string>();
  for (const occurrence of occurrences) {
    if (!occurrence.recurring) {
      rows.push({ key: occurrence.id, next: occurrence, repeats: false });
      continue;
    }
    const key = seriesKey(occurrence);
    if (seen.has(key)) continue;
    seen.add(key);
    rows.push({ key: `series:${key}`, next: occurrence, repeats: true });
  }
  return rows;
}
