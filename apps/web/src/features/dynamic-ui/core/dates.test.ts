import { describe, expect, it } from 'vitest';
import { monthLabels, readableDate, readableText } from './dates';

const TODAY = new Date(2026, 11, 1);

describe('readableDate', () => {
  it('reads ISO days as dates, with the year only when it differs', () => {
    expect(readableDate('2026-11-21', TODAY)).toBe('Nov 21');
    expect(readableDate('2027-01-08', TODAY)).toBe('Jan 8, 2027');
    expect(readableDate('Friday', TODAY)).toBe('Friday');
  });
});

describe('monthLabels', () => {
  it('reads months the same however they are written', () => {
    expect(
      monthLabels(['2025-12', '2026-01', '2026-02'], TODAY)?.labels
    ).toEqual(['Dec 2025', 'Jan 2026', 'Feb 2026']);
    expect(
      monthLabels(['2026-10-01', '2026-09-01', '2026-11-01'], TODAY)
    ).toEqual({ order: [1, 0, 2], labels: ['Sep', 'Oct', 'Nov'] });
  });

  it('leaves days that are not months, and repeated months, alone', () => {
    expect(monthLabels(['2026-10-01', '2026-10-02'], TODAY)).toBeUndefined();
    expect(monthLabels(['2026-10', '2026-10-01'], TODAY)).toBeUndefined();
    expect(monthLabels(['2026-10'], TODAY)).toBeUndefined();
  });
});

describe('readableText', () => {
  it('reads the ISO days inside text', () => {
    expect(readableText('2026-11-10 to 2026-11-30', TODAY)).toBe(
      'Nov 10 to Nov 30'
    );
    expect(readableText('invoice CW-2026-11', TODAY)).toBe(
      'invoice CW-2026-11'
    );
  });
});
