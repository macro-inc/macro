import { loadNaturalTimeForTest } from '@core/natural-time/tests/load-wasm';
import type { NaturalTimeWasmModule } from '@core/natural-time/wasm-module';
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { pickedPlanSpan, readPlanPhrase } from './plan-phrase';

let reader: NaturalTimeWasmModule;

beforeAll(async () => {
  reader = await loadNaturalTimeForTest();
});

afterEach(() => {
  vi.unstubAllEnvs();
});

/** What each offered span reads as, or why none is offered. */
function planned(phrase: string, now: Date) {
  const reading = readPlanPhrase(reader, phrase, now);
  if (reading.kind === 'unread') return reading.reason;
  return reading.options.map(({ start, end, minutes, notes }) => ({
    start: start.toISOString(),
    end: end.toISOString(),
    minutes,
    notes,
  }));
}

describe('readPlanPhrase in New York', () => {
  let monday: Date;

  beforeEach(() => {
    vi.stubEnv('TZ', 'America/New_York');
    // Monday, December 7, 2026, 10am EST.
    monday = new Date(2026, 11, 7, 10, 0);
  });

  it('plans a day, a start and a length', () => {
    expect(planned('tue 2pm 1h', monday)).toEqual([
      {
        start: '2026-12-08T19:00:00.000Z',
        end: '2026-12-08T20:00:00.000Z',
        minutes: 60,
        notes: [],
      },
    ]);
    expect(planned('fri 10am 90m', monday)).toEqual([
      {
        start: '2026-12-11T15:00:00.000Z',
        end: '2026-12-11T16:30:00.000Z',
        minutes: 90,
        notes: [],
      },
    ]);
    expect(planned('tomorrow 9am 1h30m', monday)).toMatchObject([
      { minutes: 90 },
    ]);
    expect(planned('tue 2pm 15m', monday)).toMatchObject([{ minutes: 15 }]);
  });

  it('plans a range', () => {
    expect(planned('tue 2-4pm', monday)).toEqual([
      {
        start: '2026-12-08T19:00:00.000Z',
        end: '2026-12-08T21:00:00.000Z',
        minutes: 120,
        notes: [],
      },
    ]);
  });

  it('plans an hour when no length is written, and says so', () => {
    expect(planned('tue 2pm', monday)).toEqual([
      {
        start: '2026-12-08T19:00:00.000Z',
        end: '2026-12-08T20:00:00.000Z',
        minutes: 60,
        notes: ['defaultLength'],
      },
    ]);
  });

  it('offers a guessed pm first and the am reading after it', () => {
    expect(planned('tue 2 1h', monday)).toEqual([
      {
        start: '2026-12-08T19:00:00.000Z',
        end: '2026-12-08T20:00:00.000Z',
        minutes: 60,
        notes: ['pmAssumed'],
      },
      {
        start: '2026-12-08T07:00:00.000Z',
        end: '2026-12-08T08:00:00.000Z',
        minutes: 60,
        notes: [],
      },
    ]);
  });

  it('plans across midnight', () => {
    expect(planned('tue 11pm 2h', monday)).toEqual([
      {
        start: '2026-12-09T04:00:00.000Z',
        end: '2026-12-09T06:00:00.000Z',
        minutes: 120,
        notes: [],
      },
    ]);
  });

  it('wants a time on a day', () => {
    expect(planned('tue', monday)).toBe('noTime');
    expect(planned('tomorrow', monday)).toBe('noTime');
    expect(planned('tomorrow 1h', monday)).toBe('durationWithoutTime');
  });

  it('wants a day or a time, not a length alone', () => {
    expect(planned('30m', monday)).toBe('noStart');
    expect(planned('in 2 hours', monday)).toBe('noStart');
  });

  it('refuses a span longer than a day', () => {
    expect(planned('tue 2pm 25h', monday)).toBe('tooLong');
  });

  it('refuses a span that has ended, and keeps one under way', () => {
    expect(planned('today 9am 1h', monday)).toBe('passed');
    expect(planned('today 9:30am 1h', monday)).toMatchObject([
      { start: '2026-12-07T14:30:00.000Z', minutes: 60 },
    ]);
  });

  it('refuses a start more than a year ahead', () => {
    expect(planned('dec 8 2027 2pm', monday)).toBe('tooFar');
  });

  it('refuses a start daylight saving skips', () => {
    expect(planned('mar 14 2:30am 1h', monday)).toBe('skipped');
  });

  it('passes natural_time’s own reasons on', () => {
    expect(planned('tue 2pm 45', monday)).toBe('conflict');
    expect(planned('tue 2pm 1h every week', monday)).toBe('repeating');
    expect(planned('tue 2pm 1h twice a week', monday)).toBe('repeating');
    expect(planned('tue 2pm-2pm', monday)).toBe('endBeforeStart');
    expect(planned('blue', monday)).toBe('unrecognized');
  });
});

describe('pickedPlanSpan in New York', () => {
  let monday: Date;

  beforeEach(() => {
    vi.stubEnv('TZ', 'America/New_York');
    monday = new Date(2026, 11, 7, 10, 0);
  });

  it('plans the picked day, start and length', () => {
    expect(pickedPlanSpan('2026-12-08', '14:00', 90, monday)).toEqual({
      kind: 'span',
      start: new Date('2026-12-08T19:00:00.000Z'),
      end: new Date('2026-12-08T20:30:00.000Z'),
    });
  });

  it('refuses what a typed span would', () => {
    expect(pickedPlanSpan('2026-12-07', '08:00', 60, monday)).toEqual({
      kind: 'refused',
      reason: 'passed',
    });
    expect(pickedPlanSpan('2026-12-08', '14:00', 25 * 60, monday)).toEqual({
      kind: 'refused',
      reason: 'tooLong',
    });
    expect(pickedPlanSpan('2027-12-08', '14:00', 60, monday)).toEqual({
      kind: 'refused',
      reason: 'tooFar',
    });
    expect(pickedPlanSpan('2027-03-14', '02:30', 60, monday)).toEqual({
      kind: 'refused',
      reason: 'skipped',
    });
  });
});
