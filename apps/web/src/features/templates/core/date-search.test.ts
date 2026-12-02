import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  createTemplateDateSearch,
  templateDateRuleLabel,
} from '../primitives/date-search';
import { searchTemplateDates } from './date-search';
import { addTemplateDays, resolveTemplateDates } from './dates';

const ANCHOR = new Date('2026-12-02T12:00:00Z');

describe('template date suggestions', () => {
  it('offers calendar-relative presets and keeps months as whole days', () => {
    expect(searchTemplateDates('', ANCHOR, 'UTC')).toEqual([
      { type: 'relative', days: 0 },
      { type: 'relative', days: 1 },
      { type: 'relative', days: 7 },
      { type: 'relative', days: 14 },
      { type: 'relative', days: 31 },
    ]);
  });

  it('offers days, weeks, and a fixed calendar date for a bare number', () => {
    expect(searchTemplateDates('10', ANCHOR, 'UTC')).toEqual([
      { type: 'relative', days: 10 },
      { type: 'relative', days: 70 },
      { type: 'fixed', date: '2026-12-10' },
    ]);
  });

  it('keeps explicitly typed calendar dates fixed', () => {
    expect(searchTemplateDates('Dec 10', ANCHOR, 'UTC')).toEqual([
      { type: 'fixed', date: '2026-12-10' },
    ]);
  });

  it.each([
    ['1 day', 1],
    ['2 weeks', 14],
    ['in 3 days', 3],
    ['-2 weeks', -14],
    ['1 month', 31],
  ])('reuses duration syntax %s', (query, days) => {
    expect(searchTemplateDates(query, ANCHOR, 'UTC')).toContainEqual({
      type: 'relative',
      days,
    });
  });

  it('reuses named date presets as calendar offsets', () => {
    expect(searchTemplateDates('tomorrow', ANCHOR, 'UTC')).toContainEqual({
      type: 'relative',
      days: 1,
    });
  });

  it('offers negative offsets without inventing negative calendar dates', () => {
    expect(searchTemplateDates('-10', ANCHOR, 'UTC')).toEqual([
      { type: 'relative', days: -10 },
      { type: 'relative', days: -70 },
    ]);
  });

  it('offers only one zero-offset rule', () => {
    expect(searchTemplateDates('0', ANCHOR, 'UTC')).toEqual([
      { type: 'relative', days: 0 },
    ]);
  });
  it.each([
    '1.5 days',
    '3 hours',
    '4000d',
    '-4000',
    'not a date',
    '999999999999999999999999999999d',
  ])('rejects unsupported or out-of-range rules: %s', (query) => {
    expect(searchTemplateDates(query, ANCHOR, 'UTC')).toEqual([]);
  });

  it('uses the selected anchor calendar at a timezone midnight boundary', () => {
    expect(
      searchTemplateDates(
        '1',
        new Date('2027-01-01T00:30:00Z'),
        'America/Los_Angeles'
      )
    ).toContainEqual({
      type: 'fixed',
      date: '2026-12-01',
    });
  });

  it('resolves suggestions with calendar arithmetic across daylight saving', () => {
    const anchor = new Date('2026-03-07T20:00:00Z');
    const rule = searchTemplateDates('2d', anchor, 'America/Los_Angeles')[0];
    const result = resolveTemplateDates(
      { start: null, due: rule },
      anchor,
      'America/Los_Angeles'
    );
    expect(result.due).toEqual(
      addTemplateDays(anchor, 2, 'America/Los_Angeles')
    );
    expect(result.due?.toISOString()).toBe('2026-03-09T07:00:00.000Z');
  });

  it('renders singular days, whole weeks, and negative rules against the active anchor', () => {
    expect(
      templateDateRuleLabel({ type: 'relative', days: 1 }, 'start', 'UTC')
    ).toBe('1 day after start');
    expect(
      templateDateRuleLabel({ type: 'relative', days: 7 }, 'start', 'UTC')
    ).toBe('1 week after start');
    expect(
      templateDateRuleLabel({ type: 'relative', days: -14 }, 'start', 'UTC')
    ).toBe('2 weeks before start');
    expect(
      templateDateRuleLabel({ type: 'relative', days: -1 }, 'today', 'UTC')
    ).toBe('1 day before today');
    expect(
      templateDateRuleLabel({ type: 'relative', days: 0 }, 'today', 'UTC')
    ).toBe('Apply date');
  });

  it('recalculates displayed dates when the draft anchor changes without changing rules', () => {
    createRoot((dispose) => {
      const [query, setQuery] = createSignal('1w');
      const [anchor, setAnchor] = createSignal(ANCHOR);
      const choices = createTemplateDateSearch({
        query,
        anchor,
        anchorKind: () => 'start',
        timeZone: 'UTC',
      });
      expect(choices()[0]).toEqual({
        value: { type: 'relative', days: 7 },
        displayText: '1 week after start',
        secondaryText: 'Dec 9',
      });
      setAnchor(new Date('2026-12-10T12:00:00Z'));
      expect(choices()[0].secondaryText).toBe('Dec 17');
      expect(choices()[0].value).toEqual({ type: 'relative', days: 7 });
      setQuery('Dec 20');
      expect(choices()[0]).toEqual({
        value: { type: 'fixed', date: '2026-12-20' },
        displayText: 'Dec 20',
        secondaryText: 'Fixed date',
      });
      dispose();
    });
  });
});
