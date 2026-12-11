import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { settledDependent } from './debounce';

describe('settledDependent', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  /** A settled copy of a signal that starts at `initial`, waiting 100 ms. */
  const settledSignal = <T>(
    initial: T | undefined,
    equals?: (a: T, b: T) => boolean
  ) =>
    createRoot((dispose) => {
      const [source, setSource] = createSignal(initial);
      const settled = settledDependent(source, 100, equals);
      return { settled, setSource, dispose };
    });

  it('shows the first value at once', () => {
    const { settled, setSource, dispose } = settledSignal<string>(undefined);
    expect(settled()).toBeUndefined();
    setSource('a');
    expect(settled()).toBe('a');
    dispose();
  });

  it('shows a new value once the source has kept it for the delay', () => {
    const { settled, setSource, dispose } = settledSignal('a');
    setSource('b');
    vi.advanceTimersByTime(99);
    expect(settled()).toBe('a');
    vi.advanceTimersByTime(1);
    expect(settled()).toBe('b');
    dispose();
  });

  it('shows nothing of values that change faster than the delay, only where they rest', () => {
    const { settled, setSource, dispose } = settledSignal('a');
    const seen: (string | undefined)[] = [];
    for (const value of ['b', 'c', 'd', 'e']) {
      setSource(value);
      vi.advanceTimersByTime(40);
      seen.push(settled());
    }
    expect(seen).toEqual(['a', 'a', 'a', 'a']);
    vi.advanceTimersByTime(60);
    expect(settled()).toBe('e');
    dispose();
  });

  it('cancels the wait when the source goes back to the value on show', () => {
    const { settled, setSource, dispose } = settledSignal('a');
    setSource('b');
    vi.advanceTimersByTime(50);
    setSource('a');
    vi.advanceTimersByTime(200);
    expect(settled()).toBe('a');
    dispose();
  });

  it('shows none at once', () => {
    const { settled, setSource, dispose } = settledSignal('a');
    setSource('b');
    setSource(undefined);
    expect(settled()).toBeUndefined();
    vi.advanceTimersByTime(200);
    expect(settled()).toBeUndefined();
    dispose();
  });

  it('keeps the value on show, and its wait, when the source makes an equal one', () => {
    const sameName = (a: { name: string }, b: { name: string }) =>
      a.name === b.name;
    const first = { name: 'a' };
    const { settled, setSource, dispose } = settledSignal(first, sameName);
    setSource({ name: 'a' });
    expect(settled()).toBe(first);

    setSource({ name: 'b' });
    vi.advanceTimersByTime(60);
    // A new copy of the value that is waiting.
    setSource({ name: 'b' });
    vi.advanceTimersByTime(40);
    expect(settled()).toEqual({ name: 'b' });
    dispose();
  });
});
