import { afterEach, describe, expect, it } from 'vitest';
import { formatClockRange, formatClockTime } from './clock-format';

const systemTimeZone = process.env.TZ;

afterEach(() => {
  process.env.TZ = systemTimeZone;
});

const at = (hours: number, minutes = 0) =>
  new Date(2026, 11, 7, hours, minutes);

// ICU writes some spaces as U+202F (narrow no-break space), varying by version.
const spaced = (text: string) => text.replace(/\s/gu, ' ');

const compact = (date: Date, locale: string, showDayPeriod = true) =>
  spaced(
    formatClockTime(date, '12-hour', { compact: true, showDayPeriod, locale })
  );

describe('formatClockTime', () => {
  it('keeps the compact English clock', () => {
    expect(compact(at(8), 'en-US')).toBe('8am');
    expect(compact(at(15, 15), 'en-US')).toBe('3:15pm');
    expect(spaced(formatClockTime(at(8), '12-hour', { locale: 'en-US' }))).toBe(
      '8:00am'
    );
    expect(compact(at(15, 15), 'en-US', false)).toBe('3:15');
  });

  it('closes up AM/PM where a language borrows it', () => {
    expect(compact(at(8), 'de')).toBe('8am');
    expect(compact(at(15, 15), 'de')).toBe('3:15pm');
    expect(compact(at(15, 15), 'da')).toBe('3.15pm');
  });

  it('writes a language’s own day period as it does', () => {
    expect(compact(at(8), 'ja')).toBe('午前8時');
    expect(compact(at(15, 15), 'ja')).toBe('午後3:15');
    expect(compact(at(15), 'ko')).toBe('오후 3시');
    expect(compact(at(15), 'zh-Hans')).toBe('下午3时');
    expect(compact(at(15), 'es')).toBe('3 p. m.');
    expect(compact(at(15, 15), 'es')).toBe('3:15 p. m.');
    expect(compact(at(15, 15), 'pt-PT')).toBe('3:15 da tarde');
    expect(compact(at(15, 15), 'en-CA')).toBe('3:15 p.m.');
    expect(compact(at(15), 'en-CA')).toBe('3 p.m.');
  });

  it('drops the space a hidden day period leaves', () => {
    expect(compact(at(15), 'ko', false)).toBe('3시');
    expect(compact(at(15, 15), 'ja', false)).toBe('3:15');
    expect(compact(at(15, 15), 'es', false)).toBe('3:15');
    expect(compact(at(15), 'fr-CA', false)).toBe('3 h');
  });

  it('writes the 24-hour clock in the language', () => {
    const clock = (locale: string) =>
      formatClockTime(at(15, 15), '24-hour', { compact: true, locale });
    expect(clock('ja')).toBe('15:15');
    expect(clock('da')).toBe('15.15');
  });
});

describe('formatClockRange', () => {
  const range = (start: Date, end: Date, locale: string) =>
    spaced(formatClockRange(start, end, '12-hour', { locale }));

  it('names a shared day period once, where the language puts it', () => {
    expect(range(at(14), at(16), 'en-US')).toBe('2 – 4pm');
    expect(range(at(14), at(16), 'ja')).toBe('午後2時 – 4時');
    expect(range(at(14), at(16), 'ko')).toBe('오후 2시 – 4시');
    expect(range(at(14), at(16, 30), 'es')).toBe('2 – 4:30 p. m.');
    expect(range(at(14), at(16), 'fr-CA')).toBe('2 h – 4 h p.m.');
  });

  it('names both day periods when they differ', () => {
    expect(range(at(11), at(13), 'en-US')).toBe('11am – 1pm');
    expect(range(at(11), at(13), 'ja')).toBe('午前11時 – 午後1時');
    expect(range(at(11), at(13), 'pt-PT')).toBe('11 da manhã – 1 da tarde');
  });

  it('takes a separator', () => {
    expect(
      formatClockRange(at(14), at(16), '12-hour', {
        separator: '–',
        locale: 'en-US',
      })
    ).toBe('2–4pm');
  });

  it('follows mid-session device time zone changes and explicit zones', () => {
    const start = new Date('2026-12-11T22:30:00Z');
    const end = new Date('2026-12-11T23:00:00Z');

    process.env.TZ = 'America/New_York';
    expect(
      spaced(
        formatClockTime(start, '12-hour', { compact: true, locale: 'en-US' })
      )
    ).toBe('5:30pm');
    expect(
      spaced(formatClockRange(start, end, '12-hour', { locale: 'en-US' }))
    ).toBe('5:30 – 6pm');

    process.env.TZ = 'UTC';
    expect(
      spaced(
        formatClockTime(start, '12-hour', { compact: true, locale: 'en-US' })
      )
    ).toBe('10:30pm');
    expect(
      spaced(formatClockRange(start, end, '12-hour', { locale: 'en-US' }))
    ).toBe('10:30 – 11pm');

    // Half-hour zones drop `:00` only when the formatted zone itself is on the hour.
    expect(
      spaced(
        formatClockTime(new Date('2026-12-11T18:00:00Z'), '12-hour', {
          compact: true,
          locale: 'en-US',
          timeZone: 'Asia/Kolkata',
        })
      )
    ).toBe('11:30pm');
    expect(
      spaced(
        formatClockTime(new Date('2026-12-11T18:30:00Z'), '12-hour', {
          compact: true,
          locale: 'en-US',
          timeZone: 'Asia/Kolkata',
        })
      )
    ).toBe('12am');
  });
});
