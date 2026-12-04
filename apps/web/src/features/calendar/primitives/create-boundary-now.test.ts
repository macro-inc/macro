import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createBoundaryNow } from './create-boundary-now';

const MINUTE = 60_000;
const START = new Date(2026, 11, 8, 12).getTime();

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(START);
});
afterEach(() => {
  vi.useRealTimers();
});

const at = (offsetMinutes: number) => START + offsetMinutes * MINUTE;

it('reads the time again at each boundary ahead, and never between them', () => {
  const clock = createRoot((dispose) => ({
    now: createBoundaryNow(() => [at(-5), at(90), at(30)]),
    dispose,
  }));
  vi.advanceTimersByTime(29 * MINUTE);
  expect(clock.now().getTime()).toBe(START);
  vi.advanceTimersByTime(MINUTE);
  expect(clock.now().getTime()).toBe(at(30));
  vi.advanceTimersByTime(59 * MINUTE);
  expect(clock.now().getTime()).toBe(at(30));
  vi.advanceTimersByTime(MINUTE);
  expect(clock.now().getTime()).toBe(at(90));
  clock.dispose();
});

it('waits for a boundary added after it started', () => {
  const [boundaries, setBoundaries] = createSignal<number[]>([]);
  const clock = createRoot((dispose) => ({
    now: createBoundaryNow(boundaries),
    dispose,
  }));
  vi.advanceTimersByTime(10 * MINUTE);
  expect(clock.now().getTime()).toBe(START);
  setBoundaries([at(15)]);
  vi.advanceTimersByTime(5 * MINUTE);
  expect(clock.now().getTime()).toBe(at(15));
  clock.dispose();
});
