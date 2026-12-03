import { describe, expect, it } from 'vitest';
import {
  isSameTimeZone,
  timeZonePlace,
  timeZonePromptState,
} from './time-zone';

describe('isSameTimeZone', () => {
  it('compares zone names, not their current UTC offsets', () => {
    // Edmonton and Denver share Mountain Time, and London and Lisbon share an
    // offset all year: still different zones, so the prompt asks.
    expect(isSameTimeZone('America/Edmonton', 'America/Denver')).toBe(false);
    expect(isSameTimeZone('Europe/London', 'Europe/Lisbon')).toBe(false);
    expect(isSameTimeZone('America/Edmonton', 'America/Edmonton')).toBe(true);
  });

  it('never matches a name the browser does not know to another zone', () => {
    expect(isSameTimeZone('Mars/Olympus_Mons', 'UTC')).toBe(false);
  });
});

describe('timeZonePlace', () => {
  it('names a zone by its place', () => {
    expect(timeZonePlace('America/New_York')).toBe('New York');
    expect(timeZonePlace('America/Argentina/Buenos_Aires')).toBe(
      'Buenos Aires'
    );
    expect(timeZonePlace('UTC')).toBe('UTC');
  });
});

describe('timeZonePromptState', () => {
  const stored = (timeZone: string, askToUpdate = true) => ({
    timeZone: { timeZone, source: 'setting' as const },
    askToUpdate,
  });

  it('waits until both the settings and the device zone are known', () => {
    expect(timeZonePromptState(undefined, 'Europe/London').kind).toBe(
      'waiting'
    );
    expect(timeZonePromptState(stored('Europe/London'), undefined).kind).toBe(
      'waiting'
    );
  });

  it('fills an unknown zone from the device instead of asking', () => {
    expect(
      timeZonePromptState(
        { timeZone: null, askToUpdate: true },
        'Europe/London'
      )
    ).toEqual({ kind: 'prefill', deviceZone: 'Europe/London' });
  });

  it('asks when the device is in another zone', () => {
    expect(
      timeZonePromptState(stored('America/New_York'), 'Europe/London')
    ).toEqual({
      kind: 'ask',
      deviceZone: 'Europe/London',
      timeZone: 'America/New_York',
    });
  });

  it('asks about a primary calendar zone the person never chose too', () => {
    expect(
      timeZonePromptState(
        {
          timeZone: {
            timeZone: 'America/New_York',
            source: 'primaryCalendar',
          },
          askToUpdate: true,
        },
        'America/Chicago'
      ).kind
    ).toBe('ask');
  });

  it('stays quiet in the same zone or once turned off', () => {
    expect(
      timeZonePromptState(stored('America/New_York'), 'America/New_York').kind
    ).toBe('settled');
    expect(
      timeZonePromptState(stored('America/New_York', false), 'Europe/London')
        .kind
    ).toBe('settled');
  });
});
