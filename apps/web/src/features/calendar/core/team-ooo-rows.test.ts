import { describe, expect, it } from 'vitest';
import { type TeamOooOccurrence, teamOooRows } from './team-ooo-rows';

const occurrence = (
  ownerId: string,
  eventId: string,
  key: string,
  recurring = false
): TeamOooOccurrence => ({
  id: JSON.stringify([eventId, key]),
  ownerId,
  eventId,
  recurring,
});

describe('teamOooRows', () => {
  it('lists a weekly series once, at its next occurrence, among one-off absences', () => {
    const rows = teamOooRows([
      occurrence('ana', 'weekly', '2030-01-02', true),
      occurrence('ben', 'trip', 'single'),
      occurrence('ana', 'weekly', '2030-01-09', true),
      occurrence('ana', 'weekly', '2030-01-16', true),
      occurrence('ben', 'conference', 'single'),
    ]);

    expect(
      rows.map((row) => [row.next.eventId, row.next.id, row.repeats])
    ).toEqual([
      ['weekly', JSON.stringify(['weekly', '2030-01-02']), true],
      ['trip', JSON.stringify(['trip', 'single']), false],
      ['conference', JSON.stringify(['conference', 'single']), false],
    ]);
  });

  it('keeps a series with one occurrence in range as a series', () => {
    const [row] = teamOooRows([
      occurrence('ana', 'monthly', '2030-02-01', true),
    ]);

    expect(row?.repeats).toBe(true);
  });

  it('lists every occurrence of an event without a rule, as an older server sends it', () => {
    const rows = teamOooRows([
      occurrence('ana', 'weekly', '2030-01-02'),
      occurrence('ana', 'weekly', '2030-01-09'),
    ]);

    expect(rows.map((row) => [row.next.id, row.repeats])).toEqual([
      [JSON.stringify(['weekly', '2030-01-02']), false],
      [JSON.stringify(['weekly', '2030-01-09']), false],
    ]);
  });

  it('keeps the row key of a series as its next occurrence moves on', () => {
    const before = teamOooRows([
      occurrence('ana', 'weekly', '2030-01-02', true),
      occurrence('ana', 'weekly', '2030-01-09', true),
    ]);
    const after = teamOooRows([
      occurrence('ana', 'weekly', '2030-01-09', true),
    ]);

    expect(after[0]?.key).toBe(before[0]?.key);
  });
});
