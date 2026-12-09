import { describe, expect, it } from 'vitest';
import { currentCostMonth, daysSoFar, formatCents } from './costs';

describe('teammate costs', () => {
  it('names the UTC month, whatever the local time zone says', () => {
    expect(currentCostMonth(new Date('2026-12-31T23:30:00Z'))).toBe('2026-12');
    expect(currentCostMonth(new Date('2027-01-01T00:10:00Z'))).toBe('2027-01');
  });

  it('keeps the days up to today and drops the rest of the month', () => {
    const days = ['2026-12-01', '2026-12-02', '2026-12-03'].map((date) => ({
      date,
    }));
    expect(
      daysSoFar(days, new Date('2026-12-02T12:00:00Z')).map((day) => day.date)
    ).toEqual(['2026-12-01', '2026-12-02']);
  });

  it('writes cents as dollars', () => {
    expect(formatCents(2154, 'en-US')).toBe('$21.54');
    expect(formatCents(0, 'en-US')).toBe('$0.00');
  });
});
