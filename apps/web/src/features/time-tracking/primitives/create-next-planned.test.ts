import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import type { PlannedSpan } from '../core/planned-days';
import { createNextPlanned } from './create-next-planned';

const HOUR = 60 * 60 * 1000;
const NOW = new Date('2026-11-04T15:00:00Z');

function span(id: string, startHours: number, endHours: number): PlannedSpan {
  return {
    id,
    startsAt: new Date(NOW.getTime() + startHours * HOUR).toISOString(),
    endsAt: new Date(NOW.getTime() + endHours * HOUR).toISOString(),
    minutes: (endHours - startHours) * 60,
  };
}

function nextOf(sessions: PlannedSpan[]) {
  return createRoot((dispose) => {
    onTestFinished(dispose);
    return createNextPlanned(() => sessions);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

it('moves on as each session ends', () => {
  const next = nextOf([span('first', 0, 1), span('second', 2, 3)]);
  expect(next()?.id).toBe('first');

  vi.advanceTimersByTime(HOUR);
  expect(next()?.id).toBe('second');

  vi.advanceTimersByTime(2 * HOUR);
  expect(next()).toBeUndefined();
});

it('moves on from a session that ends more than a day away once it ends', () => {
  const next = nextOf([span('long', 1, 49), span('after', 50, 51)]);
  expect(next()?.id).toBe('long');

  vi.advanceTimersByTime(24 * HOUR);
  expect(next()?.id).toBe('long');

  vi.advanceTimersByTime(25 * HOUR);
  expect(next()?.id).toBe('after');
});
