import {
  interfaceLanguageReady,
  type Language,
  setInterfaceLanguage,
} from '@app/lib/i18n';
import { format } from 'date-fns';
import { afterEach, describe, expect, it } from 'vitest';
import {
  buildRecurrenceLines,
  defaultCustomConfig,
  eventRecurrenceDescription,
  eventRecurrenceDescriptionInEnglish,
  eventRecurrenceZone,
  formatRecurrenceDescription,
  formatRecurrenceDescriptionInEnglish,
  monthlyOrdinalFor,
  parseRecurrenceConfig,
  parseRecurrenceLines,
  type RecurrenceConfig,
  recurrenceConfigForForm,
  recurrenceConfigsEqual,
  recurrenceConfigToStore,
  recurrencePresetsFor,
  rezoneRecurrenceUntil,
  zoneReadsReaderClock,
} from './recurrence';

describe('rezoneRecurrenceUntil', () => {
  it('changes only UNTIL and keeps provider fields and other recurrence properties', () => {
    const lines = [
      'RRULE:UNTIL=20300701T235959Z;FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU',
      'EXDATE:20300108T090000Z',
      'RDATE:20300110T090000Z',
    ];
    expect(
      rezoneRecurrenceUntil(lines, '2030-07-01', false, 'America/New_York')
    ).toEqual([
      'RRULE:UNTIL=20300702T035959Z;FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU',
      'EXDATE:20300108T090000Z',
      'RDATE:20300110T090000Z',
    ]);
    expect(lines[0]).toContain('UNTIL=20300701T235959Z');
  });
});

describe('parseRecurrenceLines', () => {
  it('parses useful rule fields and explicit recurrence dates', () => {
    expect(
      parseRecurrenceLines([
        'RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=WE,MO;COUNT=6;UNTIL=20261231T235959Z',
        'RDATE:20260801T090000Z,20260808T090000Z',
        'RDATE:20260808T090000Z',
        'EXDATE:20260815T090000Z',
      ])
    ).toEqual({
      hasRecurrenceRule: true,
      rule: {
        frequency: 'WEEKLY',
        interval: 2,
        byDay: [
          { weekday: 'WE', ordinal: undefined },
          { weekday: 'MO', ordinal: undefined },
        ],
        byMonthDay: [],
        byMonth: [],
        count: 6,
        until: '20261231T235959Z',
        picksDaysOtherwise: false,
      },
      additionalDates: ['20260801T090000Z', '20260808T090000Z'],
      excludedDates: ['20260815T090000Z'],
    });
  });

  it('ignores invalid selectors and defaults invalid intervals to one', () => {
    expect(
      parseRecurrenceLines([
        'rrule:FREQ=monthly;INTERVAL=0;BYDAY=0MO,XX,2TU;BYMONTHDAY=0,32,-1;BYMONTH=0,12,13',
      ]).rule
    ).toEqual({
      frequency: 'MONTHLY',
      interval: 1,
      byDay: [{ weekday: 'TU', ordinal: 2 }],
      byMonthDay: [-1],
      byMonth: [12],
      count: undefined,
      until: undefined,
      picksDaysOtherwise: false,
    });
  });
});

describe('formatRecurrenceDescription', () => {
  it.each([
    {
      name: 'daily',
      lines: ['RRULE:FREQ=DAILY'],
      expected: 'Daily',
    },
    {
      name: 'multi-day interval',
      lines: ['RRULE:FREQ=DAILY;INTERVAL=3'],
      expected: 'Every 3 days',
    },
    {
      name: 'weekly',
      lines: ['RRULE:FREQ=WEEKLY'],
      expected: 'Weekly',
    },
    {
      name: 'weekly on selected days',
      lines: ['RRULE:FREQ=WEEKLY;BYDAY=FR,MO,WE'],
      expected: 'Weekly on Monday, Wednesday, and Friday',
    },
    {
      name: 'biweekly on selected days',
      lines: ['RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH'],
      expected: 'Every 2 weeks on Tuesday and Thursday',
    },
    {
      name: 'workweek',
      lines: ['RRULE:FREQ=WEEKLY;BYDAY=FR,WE,MO,TH,TU'],
      expected: 'Every weekday',
    },
    {
      name: 'monthly on numbered days',
      lines: ['RRULE:FREQ=MONTHLY;BYMONTHDAY=1,15'],
      expected: 'Monthly on the 1st and 15th',
    },
    {
      name: 'monthly on the last day',
      lines: ['RRULE:FREQ=MONTHLY;BYMONTHDAY=-1'],
      expected: 'Monthly on the last day',
    },
    {
      name: 'monthly on an ordinal weekday',
      lines: ['RRULE:FREQ=MONTHLY;BYDAY=1MO'],
      expected: 'Monthly on the first Monday',
    },
    {
      name: 'monthly on every matching weekday',
      lines: ['RRULE:FREQ=MONTHLY;BYDAY=MO'],
      expected: 'Monthly on Monday',
    },
    {
      name: 'yearly on a date',
      lines: ['RRULE:FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=1'],
      expected: 'Yearly on January 1',
    },
    {
      name: 'yearly in selected months',
      lines: ['RRULE:FREQ=YEARLY;BYMONTH=1,7'],
      expected: 'Yearly in January and July',
    },
    {
      name: 'yearly on an ordinal weekday in a month',
      lines: ['RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=-1TH'],
      expected: 'Yearly on the last Thursday in November',
    },
    {
      name: 'hourly interval',
      lines: ['RRULE:FREQ=HOURLY;INTERVAL=6'],
      expected: 'Every 6 hours',
    },
    {
      name: 'occurrence count',
      lines: ['RRULE:FREQ=DAILY;COUNT=3'],
      expected: 'Daily · 3 occurrences',
    },
    {
      name: 'single occurrence count',
      lines: ['RRULE:FREQ=DAILY;COUNT=1'],
      expected: 'Daily · 1 occurrence',
    },
    {
      name: 'end date',
      lines: ['RRULE:FREQ=WEEKLY;UNTIL=20260831T235959Z'],
      expected: 'Weekly · until August 31, 2026',
    },
    {
      name: 'additional and excluded dates',
      lines: [
        'RRULE:FREQ=WEEKLY',
        'RDATE:20260801,20260808',
        'EXDATE:20260815,20260815',
      ],
      expected: 'Weekly · 2 additional dates · 1 exception',
    },
    {
      name: 'RDATE-only recurrence',
      lines: ['RDATE:20260801,20260808'],
      expected: 'Repeats on 2 additional dates',
    },
    {
      name: 'malformed rule',
      lines: ['RRULE:INTERVAL=2'],
      expected: 'Recurring event',
    },
    {
      name: 'a day the month never has',
      lines: ['RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30'],
      expected: 'Yearly on day 30 in February',
    },
    {
      name: 'unsupported frequency',
      lines: ['RRULE:FREQ=FORTNIGHTLY'],
      expected: 'Recurring event',
    },
    {
      name: 'invalid interval and month day values',
      lines: ['RRULE:FREQ=MONTHLY;INTERVAL=-2;BYMONTHDAY=0,35'],
      expected: 'Monthly',
    },
  ])('formats $name', ({ lines, expected }) => {
    expect(formatRecurrenceDescription(lines)).toBe(expected);
  });

  it('names the start weekday of a weekly rule without weekdays', () => {
    const lines = ['RRULE:FREQ=WEEKLY;COUNT=3'];
    // Saturday, October 24 2026 (local).
    const saturday = new Date(2026, 9, 24, 14, 0, 0);
    expect(formatRecurrenceDescription(lines, { start: saturday })).toBe(
      'Weekly on Saturday · 3 occurrences'
    );
    expect(formatRecurrenceDescription(lines)).toBe('Weekly · 3 occurrences');
    expect(
      formatRecurrenceDescription(['RRULE:FREQ=WEEKLY;BYDAY=MO'], {
        start: saturday,
      })
    ).toBe('Weekly on Monday');
  });

  it('names no start date for a rule that picks its days another way', () => {
    // Saturday, October 24 2026 (local).
    const saturday = new Date(2026, 9, 24, 14, 0, 0);
    expect(
      formatRecurrenceDescription(['RRULE:FREQ=YEARLY'], { start: saturday })
    ).toBe('Yearly on October 24');
    expect(
      formatRecurrenceDescription(['RRULE:FREQ=YEARLY;BYYEARDAY=1,100'], {
        start: saturday,
      })
    ).toBe('Yearly');
    expect(
      formatRecurrenceDescription(['RRULE:FREQ=WEEKLY;BYWEEKNO=20'], {
        start: saturday,
      })
    ).toBe('Weekly');
  });

  it('returns undefined when the lines do not declare recurrence', () => {
    expect(formatRecurrenceDescription([])).toBeUndefined();
    expect(formatRecurrenceDescription(['EXDATE:20260815'])).toBeUndefined();
    expect(formatRecurrenceDescription(['UNKNOWN:value'])).toBeUndefined();
  });
});

function restoreTimeZone(zone: string | undefined) {
  if (zone === undefined) delete process.env.TZ;
  else process.env.TZ = zone;
}

const RULES = {
  weekday: ['RRULE:FREQ=WEEKLY;BYDAY=WE'],
  weekdays: ['RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH'],
  position: ['RRULE:FREQ=MONTHLY;BYDAY=1MO'],
  monthDays: ['RRULE:FREQ=MONTHLY;BYMONTHDAY=1,15'],
  positionInMonth: ['RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=-1TH'],
  date: ['RRULE:FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=1'],
  count: ['RRULE:FREQ=DAILY;COUNT=3'],
  until: ['RRULE:FREQ=WEEKLY;UNTIL=20260831'],
  extraDates: [
    'RRULE:FREQ=WEEKLY',
    'RDATE:20260810,20260812',
    'EXDATE:20260815',
  ],
};

type Descriptions = Record<keyof typeof RULES, string>;

const ENGLISH: Descriptions = {
  weekday: 'Weekly on Wednesday',
  weekdays: 'Every 2 weeks on Tuesday and Thursday',
  position: 'Monthly on the first Monday',
  monthDays: 'Monthly on the 1st and 15th',
  positionInMonth: 'Yearly on the last Thursday in November',
  date: 'Yearly on January 1',
  count: 'Daily · 3 occurrences',
  until: 'Weekly · until August 31, 2026',
  extraDates: 'Weekly · 2 additional dates · 1 exception',
};

const TRANSLATED: Record<'de' | 'ja', Descriptions> = {
  de: {
    weekday: 'Wöchentlich am Mittwoch',
    weekdays: 'Alle 2 Wochen am Dienstag und Donnerstag',
    position: 'Monatlich am ersten Montag',
    monthDays: 'Monatlich am 1. und 15.',
    positionInMonth: 'Jährlich am letzten Donnerstag im November',
    date: 'Jährlich am 1. Januar',
    count: 'Täglich · 3-mal',
    until: 'Wöchentlich · bis zum 31. August 2026',
    extraDates: 'Wöchentlich · 2 weitere Tage · 1 Ausnahme',
  },
  ja: {
    weekday: '毎週 水曜日',
    weekdays: '2週間ごと 火曜日、木曜日',
    position: '毎月 第1月曜日',
    monthDays: '毎月 1日、15日',
    positionInMonth: '毎年 11月の最終木曜日',
    date: '毎年 1月1日',
    count: '毎日 · 3回',
    until: '毎週 · 2026年8月31日まで',
    extraDates: '毎週 · 追加日2件 · 例外1件',
  },
};

function descriptions(describe: typeof formatRecurrenceDescription) {
  return Object.fromEntries(
    Object.entries(RULES).map(([name, lines]) => [name, describe(lines)])
  );
}

async function speak(language: Language) {
  setInterfaceLanguage(language);
  await interfaceLanguageReady(10_000);
}

describe('repeat descriptions in the interface language', () => {
  const systemTimeZone = process.env.TZ;
  afterEach(() => {
    setInterfaceLanguage('en');
    restoreTimeZone(systemTimeZone);
  });

  it('read as before in English', async () => {
    await speak('en');
    expect(descriptions(formatRecurrenceDescription)).toEqual(ENGLISH);
  });

  it.each(['de', 'ja'] as const)('read in %s', async (language) => {
    await speak(language);
    expect(descriptions(formatRecurrenceDescription)).toEqual(
      TRANSLATED[language]
    );
  });

  it.each(['de', 'ja'] as const)(
    'stay English for emails and untranslated surfaces in %s',
    async (language) => {
      await speak(language);
      expect(descriptions(formatRecurrenceDescriptionInEnglish)).toEqual(
        ENGLISH
      );
    }
  );

  it('word an event’s rule in the reader’s zone in both', async () => {
    await speak('de');
    process.env.TZ = 'Europe/London';
    // 23:00 on Thursday, December 10 in New York.
    const event = (rule: string) => ({
      recurrenceLines: [`RRULE:${rule}`],
      occurrenceKey: '2026-12-11T04:00:00+00:00',
      allDay: false,
      timeZone: 'America/New_York',
    });
    expect(eventRecurrenceDescription(event('FREQ=WEEKLY;BYDAY=TH'))).toBe(
      'Wöchentlich am Freitag'
    );
    expect(
      eventRecurrenceDescriptionInEnglish(event('FREQ=WEEKLY;BYDAY=TH'))
    ).toBe('Weekly on Friday');
    expect(eventRecurrenceDescription(event('FREQ=MONTHLY;BYDAY=2TH'))).toBe(
      'Monatlich am zweiten Donnerstag (Nordamerikanische Ostküstenzeit)'
    );
    expect(
      eventRecurrenceDescriptionInEnglish(event('FREQ=MONTHLY;BYDAY=2TH'))
    ).toBe('Monthly on the second Thursday (Eastern Time)');
  });
});

// Friday, August 7 2026 (local).
const friday = new Date(2026, 7, 7, 14, 0, 0);

// Timed rules end at local end-of-day rendered in UTC, so the expected
// UNTIL depends on the zone the tests run in.
const timedUntil = (date: string) =>
  `${new Date(`${date}T23:59:59`)
    .toISOString()
    .slice(0, 19)
    .replaceAll(/[-:]/g, '')}Z`;

describe('eventRecurrenceDescription', () => {
  const systemTimeZone = process.env.TZ;
  afterEach(() => {
    restoreTimeZone(systemTimeZone);
  });

  // 23:00 on Thursday, December 10 in New York: Friday, December 11 in London.
  const thursdayNight = (rule: string) => ({
    recurrenceLines: [`RRULE:${rule}`],
    occurrenceKey: '2026-12-11T04:00:00+00:00',
    allDay: false,
    timeZone: 'America/New_York',
  });

  it('words the rule in the reader’s time zone, beside dates in that zone', () => {
    process.env.TZ = 'America/New_York';
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=WEEKLY;BYDAY=TH'))
    ).toBe('Weekly on Thursday');
    process.env.TZ = 'Europe/London';
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=WEEKLY;BYDAY=TH'))
    ).toBe('Weekly on Friday');
    expect(
      eventRecurrenceDescription(
        thursdayNight('FREQ=WEEKLY;BYDAY=TU,TH;COUNT=4')
      )
    ).toBe('Weekly on Wednesday and Friday · 4 occurrences');
    expect(eventRecurrenceDescription(thursdayNight('FREQ=WEEKLY'))).toBe(
      'Weekly on Friday'
    );
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=MONTHLY;BYMONTHDAY=10'))
    ).toBe('Monthly on the 11th');
    process.env.TZ = 'Asia/Tokyo';
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=WEEKLY;BYDAY=SU'))
    ).toBe('Weekly on Monday');
    // A zone this browser doesn't know keeps the rule as written.
    expect(
      eventRecurrenceDescription({
        ...thursdayNight('FREQ=WEEKLY;BYDAY=TH'),
        timeZone: 'Eastern Standard Time',
      })
    ).toBe('Weekly on Thursday');
  });

  it('keeps the event’s zone, and names it, for a rule no wording says there', () => {
    process.env.TZ = 'Europe/London';
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=MONTHLY;BYDAY=2TH'))
    ).toBe('Monthly on the second Thursday (Eastern Time)');
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=MONTHLY;BYMONTHDAY=-1'))
    ).toBe('Monthly on the last day (Eastern Time)');
    expect(
      eventRecurrenceDescription(thursdayNight('FREQ=MONTHLY;BYMONTHDAY=28'))
    ).toBe('Monthly on the 28th (Eastern Time)');
  });

  it('keeps the event’s days where the reader’s day changes over the year', () => {
    process.env.TZ = 'America/New_York';
    // 13:30 on Thursdays in Tokyo is 23:30 on Wednesday in New York's winter
    // and 00:30 on Thursday in its summer.
    const tokyo = (rule: string, slot: string) => ({
      recurrenceLines: [`RRULE:${rule}`],
      occurrenceKey: slot,
      allDay: false,
      timeZone: 'Asia/Tokyo',
    });
    expect(
      eventRecurrenceDescription(
        tokyo('FREQ=WEEKLY;BYDAY=TH', '2027-03-11T04:30:00+00:00')
      )
    ).toBe('Weekly on Thursday (Japan Standard Time)');
    expect(
      eventRecurrenceDescription(
        tokyo('FREQ=WEEKLY', '2027-03-11T04:30:00+00:00')
      )
    ).toBe('Weekly on Thursday (Japan Standard Time)');
    // 08:00 in Tokyo is the evening before in New York all year.
    expect(
      eventRecurrenceDescription(
        tokyo('FREQ=WEEKLY;BYDAY=TH', '2027-03-10T23:00:00+00:00')
      )
    ).toBe('Weekly on Wednesday');
  });

  it('keeps the event’s days where the zones change clocks on other dates', () => {
    process.env.TZ = 'Europe/London';
    // 19:30 on Thursdays in New York is 00:30 on Friday in London, except
    // between the two zones' clock changes (2027-03-14 to 03-28 and
    // 10-31 to 11-07), when it is 23:30 on Thursday.
    expect(
      eventRecurrenceDescription({
        recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=TH'],
        occurrenceKey: '2027-01-08T00:30:00+00:00',
        allDay: false,
        timeZone: 'America/New_York',
      })
    ).toBe('Weekly on Thursday (Eastern Time)');
  });

  it('keeps the event’s days where a shifted day is not in every month', () => {
    process.env.TZ = 'America/Los_Angeles';
    // 01:00 on the 29th in New York is 22:00 on the 28th in Los Angeles,
    // which every month has, while not every month has a 29th.
    expect(
      eventRecurrenceDescription({
        recurrenceLines: ['RRULE:FREQ=MONTHLY;BYMONTHDAY=29'],
        occurrenceKey: '2026-12-29T06:00:00+00:00',
        allDay: false,
        timeZone: 'America/New_York',
      })
    ).toBe('Monthly on the 29th (Eastern Time)');
    process.env.TZ = 'Europe/London';
    // A Thursday in November in New York can be a Friday in December in
    // London.
    expect(
      eventRecurrenceDescription(
        thursdayNight('FREQ=YEARLY;BYMONTH=11;BYDAY=TH')
      )
    ).toBe('Yearly on Thursday in November (Eastern Time)');
  });

  it('reads an all-day series by its dates in any zone', () => {
    process.env.TZ = 'Asia/Tokyo';
    expect(
      eventRecurrenceDescription({
        recurrenceLines: ['RRULE:FREQ=WEEKLY;COUNT=3'],
        occurrenceKey: '2026-10-24',
        allDay: true,
      })
    ).toBe('Weekly on Saturday · 3 occurrences');
  });
});

describe('buildRecurrenceLines', () => {
  it('serializes the shapes the custom editor produces', () => {
    expect(
      buildRecurrenceLines(
        { frequency: 'DAILY', interval: 1, byDay: [], ends: { kind: 'never' } },
        false
      )
    ).toEqual(['RRULE:FREQ=DAILY']);
    expect(
      buildRecurrenceLines(
        {
          frequency: 'WEEKLY',
          interval: 2,
          byDay: ['FR', 'MO'],
          ends: { kind: 'after', count: 13 },
        },
        false
      )
    ).toEqual(['RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;COUNT=13']);
    expect(
      buildRecurrenceLines(
        {
          frequency: 'MONTHLY',
          interval: 1,
          byDay: [],
          monthlyByDay: { ordinal: 1, weekday: 'FR' },
          ends: { kind: 'on', date: '2026-11-06' },
        },
        false
      )
    ).toEqual([
      `RRULE:FREQ=MONTHLY;BYDAY=1FR;UNTIL=${timedUntil('2026-11-06')}`,
    ]);
  });

  it('serializes timed UNTIL in the recurrence timezone', () => {
    expect(
      buildRecurrenceLines(
        {
          frequency: 'DAILY',
          interval: 1,
          byDay: [],
          ends: { kind: 'on', date: '2026-08-22' },
        },
        false,
        'America/Los_Angeles'
      )
    ).toEqual(['RRULE:FREQ=DAILY;UNTIL=20260823T065959Z']);
  });

  it('uses a date-valued UNTIL for all-day events', () => {
    expect(
      buildRecurrenceLines(
        {
          frequency: 'DAILY',
          interval: 1,
          byDay: [],
          ends: { kind: 'on', date: '2026-11-06' },
        },
        true
      )
    ).toEqual(['RRULE:FREQ=DAILY;UNTIL=20261106']);
  });
});

describe('parseRecurrenceConfig', () => {
  it('round-trips everything the editor can build', () => {
    const configs: RecurrenceConfig[] = [
      { frequency: 'DAILY', interval: 3, byDay: [], ends: { kind: 'never' } },
      {
        frequency: 'WEEKLY',
        interval: 1,
        byDay: ['MO', 'WE', 'FR'],
        ends: { kind: 'after', count: 5 },
      },
      {
        frequency: 'MONTHLY',
        interval: 2,
        byDay: [],
        monthlyByDay: { ordinal: -1, weekday: 'SU' },
        ends: { kind: 'on', date: '2027-01-31' },
      },
      { frequency: 'YEARLY', interval: 1, byDay: [], ends: { kind: 'never' } },
    ];
    for (const config of configs) {
      const parsed = parseRecurrenceConfig(buildRecurrenceLines(config, false));
      expect(parsed).toBeDefined();
      expect(recurrenceConfigsEqual(parsed as RecurrenceConfig, config)).toBe(
        true
      );
    }
  });

  it('parses UNTIL values Google emits as the local end date', () => {
    const parsed = parseRecurrenceConfig([
      'RRULE:FREQ=WEEKLY;UNTIL=20261106T045959Z;BYDAY=FR',
    ]);
    // 2026-11-06T04:59:59Z is 23:59:59 the previous evening in US Eastern;
    // the config surfaces whatever calendar date that instant falls on here.
    const localDate = format(
      new Date(Date.UTC(2026, 10, 6, 4, 59, 59)),
      'yyyy-MM-dd'
    );
    expect(parsed?.ends).toEqual({ kind: 'on', date: localDate });
  });

  it('round-trips timed UNTIL in the recurrence timezone', () => {
    const lines = ['RRULE:FREQ=DAILY;UNTIL=20260823T065959Z'];
    const parsed = parseRecurrenceConfig(lines, 'America/Los_Angeles');
    expect(parsed?.ends).toEqual({ kind: 'on', date: '2026-08-22' });
    expect(
      parsed && buildRecurrenceLines(parsed, false, 'America/Los_Angeles')
    ).toEqual(lines);
  });

  it('declines rules it cannot round-trip', () => {
    expect(parseRecurrenceConfig([])).toBeUndefined();
    expect(
      parseRecurrenceConfig(['RRULE:FREQ=MONTHLY;BYMONTHDAY=15'])
    ).toBeUndefined();
    expect(
      parseRecurrenceConfig([
        'RRULE:FREQ=DAILY',
        'EXDATE;TZID=UTC:20260810T140000',
      ])
    ).toBeUndefined();
    expect(parseRecurrenceConfig(['RRULE:FREQ=HOURLY'])).toBeUndefined();
    expect(
      parseRecurrenceConfig(['RRULE:FREQ=WEEKLY;BYDAY=2FR'])
    ).toBeUndefined();
  });
});

describe('recurrencePresetsFor', () => {
  it('phrases presets from the start date like Google', () => {
    const labels = recurrencePresetsFor(friday).map((preset) => preset.label);
    expect(labels).toEqual([
      'Daily',
      'Weekly on Friday',
      'Monthly on the first Friday',
      'Yearly on August 7',
      'Every weekday',
    ]);
  });

  it('uses "last" for a fifth weekday of the month', () => {
    // Friday, July 31 2026 is the fifth Friday.
    expect(monthlyOrdinalFor(new Date(2026, 6, 31))).toEqual({
      ordinal: -1,
      weekday: 'FR',
    });
    const monthly = recurrencePresetsFor(new Date(2026, 6, 31)).find(
      (preset) => preset.id === 'monthly'
    );
    expect(monthly?.label).toBe('Monthly on the last Friday');
  });

  it('matches parsed configs back to presets', () => {
    for (const preset of recurrencePresetsFor(friday)) {
      const parsed = parseRecurrenceConfig(
        buildRecurrenceLines(preset.config, false)
      );
      expect(parsed).toBeDefined();
      expect(
        recurrenceConfigsEqual(parsed as RecurrenceConfig, preset.config)
      ).toBe(true);
    }
  });
});

describe('defaultCustomConfig', () => {
  it('starts weekly on the event weekday', () => {
    expect(defaultCustomConfig(friday)).toEqual({
      frequency: 'WEEKLY',
      interval: 1,
      byDay: ['FR'],
      ends: { kind: 'never' },
    });
  });
});

describe('zoneReadsReaderClock', () => {
  const systemTimeZone = process.env.TZ;
  afterEach(() => {
    restoreTimeZone(systemTimeZone);
  });

  it('holds for another zone only while its clock reads the same', () => {
    process.env.TZ = 'Europe/London';
    expect(
      zoneReadsReaderClock('Europe/Lisbon', new Date('2026-12-11T04:00:00Z'))
    ).toBe(true);
    expect(
      zoneReadsReaderClock('America/New_York', new Date('2026-12-11T04:00:00Z'))
    ).toBe(false);
    expect(
      zoneReadsReaderClock('Etc/UTC', new Date('2026-07-01T12:00:00Z'))
    ).toBe(false);
    expect(
      zoneReadsReaderClock('Etc/UTC', new Date('2026-12-01T12:00:00Z'))
    ).toBe(true);
  });

  it('compares half-hour zones by the minute', () => {
    process.env.TZ = 'Asia/Kolkata';
    expect(
      zoneReadsReaderClock('Asia/Kolkata', new Date('2026-12-11T04:00:00Z'))
    ).toBe(true);
    expect(
      zoneReadsReaderClock('Asia/Kathmandu', new Date('2026-12-11T04:00:00Z'))
    ).toBe(false);
  });

  it('holds for nothing it cannot read', () => {
    process.env.TZ = 'America/New_York';
    expect(
      zoneReadsReaderClock('Not/AZone', new Date('2026-12-11T04:00:00Z'))
    ).toBe(false);
    expect(zoneReadsReaderClock('America/New_York', new Date(Number.NaN))).toBe(
      false
    );
  });
});

describe('eventRecurrenceZone', () => {
  const systemTimeZone = process.env.TZ;
  afterEach(() => {
    restoreTimeZone(systemTimeZone);
  });

  // 22:00 on Thursday, December 17 in New York.
  const newYork = {
    allDay: false,
    timeZone: 'America/New_York',
    occurrenceKey: '2026-12-18T03:00:00Z',
  };
  // 08:00 on Monday, December 14 in Tokyo.
  const tokyo = {
    allDay: false,
    timeZone: 'Asia/Tokyo',
    occurrenceKey: '2026-12-13T23:00:00Z',
  };

  it('counts the days the reader’s calendar runs ahead of or behind the event’s', () => {
    process.env.TZ = 'UTC';
    expect(eventRecurrenceZone(newYork)).toEqual({
      timeZone: 'America/New_York',
      shift: 1,
      slot: newYork.occurrenceKey,
    });
    expect(eventRecurrenceZone(tokyo)).toEqual({
      timeZone: 'Asia/Tokyo',
      shift: -1,
      slot: tokyo.occurrenceKey,
    });
    process.env.TZ = 'America/Los_Angeles';
    expect(eventRecurrenceZone(newYork)).toBeUndefined();
    expect(eventRecurrenceZone({ ...newYork, allDay: true })).toBeUndefined();
    // A clock left in UTC on a device that moved on.
    expect(eventRecurrenceZone(newYork, 'UTC')?.shift).toBe(1);
  });

  it('has no shift where the reader’s day changes over the year', () => {
    process.env.TZ = 'America/New_York';
    // 13:30 in Tokyo is 23:30 the day before in New York's winter and 00:30
    // the same day in its summer.
    expect(
      eventRecurrenceZone({
        allDay: false,
        timeZone: 'Asia/Tokyo',
        occurrenceKey: '2027-01-07T04:30:00Z',
      })
    ).toEqual({
      timeZone: 'Asia/Tokyo',
      shift: null,
      slot: '2027-01-07T04:30:00Z',
    });
  });
});

describe('recurrenceConfigForForm', () => {
  const weekly = (byDay: RecurrenceConfig['byDay']): RecurrenceConfig => ({
    frequency: 'WEEKLY',
    interval: 1,
    byDay,
    ends: { kind: 'never' },
  });
  const slot = '2026-12-18T03:00:00Z';
  const ahead = { timeZone: 'America/New_York', shift: 1, slot };

  it('moves weekly days into the reader’s and back', () => {
    expect(recurrenceConfigForForm(weekly(['TH', 'SA']), ahead).byDay).toEqual([
      'FR',
      'SU',
    ]);
    expect(recurrenceConfigToStore(weekly(['FR', 'SU']), ahead).byDay).toEqual([
      'TH',
      'SA',
    ]);
    const behind = { timeZone: 'Asia/Tokyo', shift: -1, slot };
    expect(recurrenceConfigForForm(weekly(['SU']), behind).byDay).toEqual([
      'SA',
    ]);
    expect(recurrenceConfigToStore(weekly(['SA']), behind).byDay).toEqual([
      'SU',
    ]);
  });

  it('keeps a monthly nth weekday, and every rule without a fixed shift, in the event’s days', () => {
    const monthly: RecurrenceConfig = {
      frequency: 'MONTHLY',
      interval: 1,
      byDay: [],
      monthlyByDay: { ordinal: 3, weekday: 'TH' },
      ends: { kind: 'never' },
    };
    expect(recurrenceConfigForForm(monthly, ahead)).toEqual(monthly);
    expect(recurrenceConfigToStore(monthly, ahead)).toEqual(monthly);
    const varies = { timeZone: 'Asia/Tokyo', shift: null, slot };
    expect(recurrenceConfigForForm(weekly(['TH']), varies).byDay).toEqual([
      'TH',
    ]);
    expect(recurrenceConfigToStore(weekly(['TH']), varies).byDay).toEqual([
      'TH',
    ]);
  });
});
