import { describe, expect, it } from 'vitest';
import {
  agoParts,
  feel,
  feelingBand,
  feelingSeries,
  type Impression,
  nudgesOf,
  type PersonSummary,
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
    status: 'neutral',
    forgotten: false,
    ...fields,
  };
}

describe('teammate people: feeling', () => {
  it('fades an act by its half-life', () => {
    const fresh = feel([{ at: daysAgo(0), act: 'helped', importance: 2 }], NOW);
    const old = feel([{ at: daysAgo(60), act: 'helped', importance: 2 }], NOW);
    expect(fresh.like).toBeGreaterThan(0);
    // Sixty days is helped's half-life: about half the weight is left.
    expect(old.like).toBeLessThan(fresh.like);
    expect(old.like).toBeGreaterThan(fresh.like / 3);
  });

  it('moves nothing for flattery, however much of it', () => {
    const flattery: Impression[] = Array.from({ length: 5 }, (_, day) => ({
      at: daysAgo(day),
      act: 'flattery',
      importance: 3,
    }));
    expect(feel(flattery, NOW)).toEqual({ like: 0, trust: 0, respect: 0 });
  });

  it('counts the same act again inside thirty days for less', () => {
    const once = feel([{ at: daysAgo(1), act: 'kind', importance: 2 }], NOW);
    const twice = feel(
      [
        { at: daysAgo(2), act: 'kind', importance: 2 },
        { at: daysAgo(1), act: 'kind', importance: 2 },
      ],
      NOW
    );
    expect(twice.like).toBeLessThan(once.like * 2);
    expect(twice.like).toBeGreaterThan(once.like);
  });

  it('leaves out what happened after the moment it is read for', () => {
    const later = feel(
      [{ at: daysAgo(-5), act: 'contempt', importance: 3 }],
      NOW
    );
    expect(later).toEqual({ like: 0, trust: 0, respect: 0 });
  });

  it('reads a broken promise and a false claim as cold, whatever the liking', () => {
    const feeling = feel(
      [
        { at: daysAgo(30), act: 'helped', importance: 2 },
        { at: daysAgo(20), act: 'broke_word', importance: 2 },
        { at: daysAgo(10), act: 'false_claim', importance: 3 },
      ],
      NOW
    );
    expect(stanceOf(feeling)).toBe('cold');
    expect(feelingBand(feeling.trust)).toMatch(/down|low/);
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

describe('teammate people: over time', () => {
  it('draws each dimension day by day, rising as good acts land', () => {
    const series = feelingSeries(
      [
        { at: daysAgo(20), act: 'helped', importance: 2 },
        { at: daysAgo(5), act: 'kept_word', importance: 2 },
      ],
      NOW
    );
    expect(series).toHaveLength(91);
    expect(series.at(-1)?.at).toBe(NOW.toISOString());
    expect(series[0]).toMatchObject({ like: 0, trust: 0, respect: 0 });
    const beforeWord = series.at(-7)?.trust ?? 0;
    expect(series.at(-1)?.trust).toBeGreaterThan(beforeWord);
  });

  it('says what an act moved, biggest first', () => {
    expect(nudgesOf('false_claim')).toEqual([
      { dimension: 'trust', up: false, strong: true },
      { dimension: 'respect', up: false, strong: false },
      { dimension: 'like', up: false, strong: false },
    ]);
    expect(nudgesOf('flattery')).toEqual([]);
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
