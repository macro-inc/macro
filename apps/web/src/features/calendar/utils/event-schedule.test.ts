import {
  interfaceLanguageReady,
  type Language,
  setInterfaceLanguage,
} from '@app/lib/i18n';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CalendarTimeFormat } from '../types';
import {
  formatEventSchedule,
  formatEventScheduleInEnglish,
} from './event-schedule';

vi.hoisted(() => {
  process.env.TZ = 'America/New_York';
});

const EVENTS = {
  meeting: {
    start: '2026-12-09T15:00:00.000Z',
    end: '2026-12-09T16:00:00.000Z',
    allDay: false,
  },
  overnight: {
    start: '2026-12-10T04:00:00.000Z',
    end: '2026-12-10T06:00:00.000Z',
    allDay: false,
  },
  reminder: {
    start: '2026-12-09T15:00:00.000Z',
    end: '2026-12-09T15:00:00.000Z',
    allDay: false,
  },
  holiday: { start: '2026-12-09', end: '2026-12-10', allDay: true },
  trip: { start: '2026-12-09', end: '2026-12-12', allDay: true },
};

type Schedules = Record<keyof typeof EVENTS, string>;

const ENGLISH: Schedules = {
  meeting: 'Wed, Dec 9 @ 10 – 11am',
  overnight: 'Wed, Dec 9 @ 11pm – Thu, Dec 10 @ 1am',
  reminder: 'Wed, Dec 9 @ 10am · No duration',
  holiday: 'Wed, Dec 9 · All day',
  trip: 'Dec 9 – Dec 11 · All day',
};

const TRANSLATED: Record<'de' | 'ja', Schedules> = {
  de: {
    meeting: 'Mi., 9. Dez., 10:00 – 11:00',
    overnight: 'Mi., 9. Dez., 23:00 – Do., 10. Dez., 01:00',
    reminder: 'Mi., 9. Dez., 10:00 · Ohne Dauer',
    holiday: 'Mi., 9. Dez. · Ganztägig',
    trip: '9. Dez. – 11. Dez. · Ganztägig',
  },
  ja: {
    meeting: '12月9日(水) 10:00 – 11:00',
    overnight: '12月9日(水) 23:00～12月10日(木) 01:00',
    reminder: '12月9日(水) 10:00 · 所要時間なし',
    holiday: '12月9日(水) · 終日',
    trip: '12月9日～12月11日 · 終日',
  },
};

const TRANSLATED_12_HOUR: Record<
  'de' | 'ja',
  Pick<Schedules, 'meeting' | 'overnight' | 'reminder'>
> = {
  de: {
    meeting: 'Mi., 9. Dez., 10 – 11am',
    overnight: 'Mi., 9. Dez., 11pm – Do., 10. Dez., 1am',
    reminder: 'Mi., 9. Dez., 10am · Ohne Dauer',
  },
  ja: {
    meeting: '12月9日(水) 午前10時 – 11時',
    overnight: '12月9日(水) 午後11時～12月10日(木) 午前1時',
    reminder: '12月9日(水) 午前10時 · 所要時間なし',
  },
};

function schedules(
  format: typeof formatEventSchedule,
  timeFormat: CalendarTimeFormat
) {
  return Object.fromEntries(
    Object.entries(EVENTS).map(([name, event]) => [
      name,
      format(event, timeFormat),
    ])
  );
}

async function speak(language: Language) {
  setInterfaceLanguage(language);
  await interfaceLanguageReady(10_000);
}

afterEach(() => {
  setInterfaceLanguage('en');
});

describe('the event schedule line', () => {
  it('reads as before in English', async () => {
    await speak('en');
    expect(schedules(formatEventSchedule, '12-hour')).toEqual(ENGLISH);
  });

  it.each(['de', 'ja'] as const)(
    'reads in the interface language in %s',
    async (language) => {
      await speak(language);
      expect(schedules(formatEventSchedule, '24-hour')).toEqual(
        TRANSLATED[language]
      );
    }
  );

  it.each(['de', 'ja'] as const)(
    'writes the 12-hour clock in the interface language in %s',
    async (language) => {
      await speak(language);
      const schedule = schedules(formatEventSchedule, '12-hour');
      expect({
        meeting: schedule.meeting,
        overnight: schedule.overnight,
        reminder: schedule.reminder,
      }).toEqual(TRANSLATED_12_HOUR[language]);
    }
  );

  it.each(['de', 'ja'] as const)(
    'stays English for emails and untranslated surfaces in %s',
    async (language) => {
      await speak(language);
      expect(schedules(formatEventScheduleInEnglish, '12-hour')).toEqual(
        ENGLISH
      );
    }
  );
});
