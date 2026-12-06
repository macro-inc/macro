import { describe, expect, it } from 'vitest';
import {
  agoParts,
  feelingBand,
  nudgesOf,
  type PersonSummary,
  parseAct,
  parseChannel,
  sortPeople,
  stanceOf,
  statusOf,
} from './people';

const NOW = new Date('2026-12-03T12:00:00Z');
const daysAgo = (days: number) =>
  new Date(NOW.getTime() - days * 86_400_000).toISOString();

function person(
  name: string,
  fields: Partial<PersonSummary> = {}
): PersonSummary {
  return {
    id: `macro|${name.toLowerCase()}@example.com`,
    name,
    handle: `${name.toLowerCase()}@example.com`,
    feeling: { like: 0, trust: 0, respect: 0 },
    known: true,
    status: 'neutral',
    forgotten: false,
    ...fields,
  };
}

describe('teammate people: feeling', () => {
  it('reads a broken promise and a false claim as cold, whatever the liking', () => {
    const feeling = { like: 14, trust: -32, respect: -9 };
    expect(stanceOf(feeling)).toBe('cold');
    expect(feelingBand(feeling.trust)).toBe('down');
  });

  it('says nothing for a dimension too close to zero', () => {
    expect(feelingBand(11)).toBeUndefined();
    expect(feelingBand(12)).toBe('up');
    expect(feelingBand(-45)).toBe('low');
  });
});

describe('teammate people: status', () => {
  it('names the relationship from the stance and how strong it runs', () => {
    expect(statusOf({ like: 0, trust: 0, respect: 0 }, false)).toBe('justMet');
    expect(statusOf({ like: 0, trust: 0, respect: 0 }, true)).toBe('neutral');
    expect(statusOf({ like: 15, trust: 5, respect: 0 }, true)).toBe('friendly');
    expect(statusOf({ like: 25, trust: 22, respect: 21 }, true)).toBe('close');
    expect(statusOf({ like: 50, trust: 0, respect: 0 }, true)).toBe('close');
    expect(statusOf({ like: -15, trust: 0, respect: 0 }, true)).toBe('wary');
    expect(statusOf({ like: 30, trust: -60, respect: 0 }, true)).toBe(
      'thinIce'
    );
  });
});

describe('teammate people: acts', () => {
  it('says what an act moved, biggest first, from the values it carries', () => {
    expect(nudgesOf({ like: -4, trust: -20, respect: -8 })).toEqual([
      { dimension: 'trust', up: false, strong: true },
      { dimension: 'respect', up: false, strong: false },
      { dimension: 'like', up: false, strong: false },
    ]);
    expect(nudgesOf({ like: 0, trust: 0, respect: 0 })).toEqual([]);
  });

  it('reads an act or channel this build doesn’t know without failing', () => {
    expect(parseAct('kept_word')).toBe('kept_word');
    expect(parseAct('shared_credit')).toBe('other');
    expect(parseChannel('call')).toBe('call');
    expect(parseChannel(null)).toBeUndefined();
    expect(parseChannel('sms')).toBeUndefined();
  });
});

describe('teammate people: list', () => {
  const people = [
    person('Ana', {
      status: 'friendly',
      feeling: { like: 15, trust: 5, respect: 0 },
      lastContact: daysAgo(9),
    }),
    person('Ben', { status: 'wary', lastContact: daysAgo(1) }),
    person('Cy', {
      status: 'close',
      feeling: { like: 30, trust: 30, respect: 30 },
      lastContact: daysAgo(3),
    }),
    person('Di', {
      status: 'friendly',
      feeling: { like: 30, trust: 5, respect: 0 },
      lastContact: daysAgo(2),
    }),
  ];
  const names = (shown: PersonSummary[]) => shown.map(({ name }) => name);

  it('orders closest first, then by how warm, then the most recent', () => {
    expect(names(sortPeople(people, 'closeness'))).toEqual([
      'Cy',
      'Di',
      'Ana',
      'Ben',
    ]);
  });

  it('orders by last contact', () => {
    expect(names(sortPeople(people, 'recent'))).toEqual([
      'Ben',
      'Di',
      'Cy',
      'Ana',
    ]);
  });

  it('says how long ago in the largest whole unit', () => {
    expect(agoParts(daysAgo(0.01), NOW)).toEqual({
      value: -14,
      unit: 'minute',
    });
    expect(agoParts(daysAgo(2), NOW)).toEqual({ value: -2, unit: 'day' });
    expect(agoParts(daysAgo(15), NOW)).toEqual({ value: -2, unit: 'week' });
    expect(agoParts(daysAgo(400), NOW)).toEqual({ value: -1, unit: 'year' });
  });
});
