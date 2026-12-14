import { describe, expect, it } from 'vitest';
import {
  decayedScore,
  FRECENCY_HALF_LIFE_MS,
  type FrecencyTable,
  frecencyBoost,
  frecencyScore,
  prune,
  recordVisit,
  sortByFrecency,
  VISIT_COALESCE_MS,
} from './frecency';

const NOW = Date.parse('2026-12-14T12:00:00Z');
const DAY = 24 * 60 * 60 * 1000;

function visits(id: string, times: number[]): FrecencyTable {
  return times.reduce<FrecencyTable>(
    (table, at) => recordVisit(table, id, at),
    {}
  );
}

describe('frecency', () => {
  it('halves a score every half-life', () => {
    const entry = { score: 4, at: NOW };
    expect(decayedScore(entry, NOW)).toBe(4);
    expect(decayedScore(entry, NOW + FRECENCY_HALF_LIFE_MS)).toBeCloseTo(2);
    expect(decayedScore(undefined, NOW)).toBe(0);
  });

  it('ranks a channel opened daily above a doc opened once a minute ago', () => {
    const daily = visits(
      'channel',
      Array.from({ length: 7 }, (_, day) => NOW - (6 - day) * DAY)
    );
    const once = visits('doc', [NOW - 60_000]);
    expect(decayedScore(daily.channel, NOW)).toBeGreaterThan(5);
    expect(decayedScore(once.doc, NOW)).toBeCloseTo(1, 3);
  });

  it('counts opens close together once', () => {
    const table = visits('doc', [NOW]);
    expect(recordVisit(table, 'doc', NOW + VISIT_COALESCE_MS - 1)).toBe(table);
    const later = recordVisit(table, 'doc', NOW + VISIT_COALESCE_MS);
    expect(later.doc.score).toBeCloseTo(2, 2);
  });

  it('forgets the lowest scores past capacity', () => {
    let table: FrecencyTable = {};
    table = recordVisit(table, 'old', NOW - 30 * DAY, 2);
    table = recordVisit(table, 'mid', NOW - DAY, 2);
    table = recordVisit(table, 'new', NOW, 2);
    expect(Object.keys(table).sort()).toEqual(['mid', 'new']);
    expect(prune(table, NOW, 5)).toBe(table);
  });

  it('counts an unrecorded item as opened once at its last view', () => {
    expect(frecencyScore(undefined, NOW, NOW)).toBe(1);
    expect(frecencyScore(undefined, NOW - FRECENCY_HALF_LIFE_MS, NOW)).toBe(
      0.5
    );
    expect(frecencyScore(undefined, 0, NOW)).toBe(0);
    expect(frecencyScore({ score: 3, at: NOW }, NOW, NOW)).toBe(3);
  });

  it('boosts logarithmically, nothing for never opened', () => {
    expect(frecencyBoost(0)).toBe(0);
    expect(frecencyBoost(1)).toBeLessThan(frecencyBoost(3));
    // The tenth open lifts less than the second.
    expect(frecencyBoost(10) - frecencyBoost(9)).toBeLessThan(
      frecencyBoost(2) - frecencyBoost(1)
    );
  });

  it('sorts by score, keeping order among equals', () => {
    const scores: Record<string, number> = { a: 0, b: 2, c: 0, d: 2, e: 5 };
    expect(
      sortByFrecency(['a', 'b', 'c', 'd', 'e'], (id) => scores[id])
    ).toEqual(['e', 'b', 'd', 'a', 'c']);
  });
});
