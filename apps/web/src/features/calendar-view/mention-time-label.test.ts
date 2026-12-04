import {
  interfaceLanguageReady,
  type Language,
  setInterfaceLanguage,
  t,
} from '@app/lib/i18n';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calendarMentionTimeLabel } from './mention-time-label';

vi.hoisted(() => {
  process.env.TZ = 'America/New_York';
});

// Friday, December 4, 2026, 10am in New York.
const NOW = new Date('2026-12-04T15:00:00Z');

const timed = (startsAt: string) => ({
  kind: 'timed' as const,
  startsAt,
  endsAt: startsAt,
});
const allDay = (startDate: string) => ({
  kind: 'allDay' as const,
  startDate,
  endDate: startDate,
});

// Each starts at 3pm New York time.
const EVENTS = {
  today: timed('2026-12-04T20:00:00Z'),
  thisWeek: timed('2026-12-10T20:00:00Z'),
  aWeekAway: timed('2026-12-11T20:00:00Z'),
  nextWeek: timed('2026-12-14T20:00:00Z'),
  nextYear: timed('2027-01-15T20:00:00Z'),
  yesterday: timed('2026-12-03T20:00:00Z'),
  allDayToday: allDay('2026-12-04'),
  allDayThisWeek: allDay('2026-12-07'),
  allDayNextWeek: allDay('2026-12-14'),
};

type Labels = Record<keyof typeof EVENTS, string | undefined>;

const at = (date: string, time: string) =>
  t('calendar.previewDayTime', { date, time });

const ENGLISH: Labels = {
  today: '3:00 PM',
  thisWeek: 'Thursday · 3:00 PM',
  aWeekAway: 'Dec 11 · 3:00 PM',
  nextWeek: 'Dec 14 · 3:00 PM',
  nextYear: 'Jan 15, 2027 · 3:00 PM',
  yesterday: 'Dec 3 · 3:00 PM',
  allDayToday: 'Today',
  allDayThisWeek: 'Monday',
  allDayNextWeek: 'Dec 14',
};

/**
 * What the chips say in the interface language, read after it has loaded:
 * the dates and times are the browser's, the words around them the
 * language's messages.
 */
const TRANSLATED: Record<'de' | 'ja', () => Labels> = {
  de: () => ({
    today: '15:00',
    thisWeek: at('Donnerstag', '15:00'),
    aWeekAway: at('11. Dez.', '15:00'),
    nextWeek: at('14. Dez.', '15:00'),
    nextYear: at('15. Jan. 2027', '15:00'),
    yesterday: at('3. Dez.', '15:00'),
    allDayToday: t('calendar.today'),
    allDayThisWeek: 'Montag',
    allDayNextWeek: '14. Dez.',
  }),
  ja: () => ({
    today: '15:00',
    thisWeek: at('木曜日', '15:00'),
    aWeekAway: at('12月11日', '15:00'),
    nextWeek: at('12月14日', '15:00'),
    nextYear: at('2027年1月15日', '15:00'),
    yesterday: at('12月3日', '15:00'),
    allDayToday: t('calendar.today'),
    allDayThisWeek: '月曜日',
    allDayNextWeek: '12月14日',
  }),
};

function labels(timeFormat: '12-hour' | '24-hour'): Labels {
  return Object.fromEntries(
    Object.entries(EVENTS).map(([name, time]) => [
      name,
      calendarMentionTimeLabel(time, timeFormat, NOW),
    ])
  ) as Labels;
}

async function speak(language: Language) {
  setInterfaceLanguage(language);
  await interfaceLanguageReady(10_000);
}

afterEach(() => {
  setInterfaceLanguage('en');
});

describe("a mentioned event's chip label", () => {
  it('names the weekday only within the coming week, in English', async () => {
    await speak('en');
    expect(labels('12-hour')).toEqual(ENGLISH);
  });

  it.each(['de', 'ja'] as const)(
    'reads in the interface language in %s',
    async (language) => {
      await speak(language);
      expect(labels('24-hour')).toEqual(TRANSLATED[language]());
    }
  );

  it.each([
    ['en', '24-hour', 'Thursday', '15:00'],
    ['de', '12-hour', 'Donnerstag', '3:00 PM'],
    ['ja', '12-hour', '木曜日', '午後3:00'],
  ] as const)(
    "keeps the person's clock in %s on a %s clock",
    async (language, timeFormat, weekday, time) => {
      await speak(language);
      expect(calendarMentionTimeLabel(EVENTS.thisWeek, timeFormat, NOW)).toBe(
        at(weekday, time)
      );
    }
  );

  it('has no label for a start it cannot read', async () => {
    await speak('en');
    expect(
      calendarMentionTimeLabel(timed('not a time'), '12-hour', NOW)
    ).toBeUndefined();
    expect(
      calendarMentionTimeLabel(allDay('not a date'), '12-hour', NOW)
    ).toBeUndefined();
  });
});
