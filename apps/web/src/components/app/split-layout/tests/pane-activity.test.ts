import { createMemo, createRoot, createSignal, onCleanup } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  createLiveInterval,
  holdWhileParked,
  shownAfterPaint,
  whileLive,
} from '../pane-activity';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
});

const inRoot = <T>(build: () => T): T =>
  createRoot((done) => {
    dispose = done;
    return build();
  });

/** Effects run after the current synchronous work; let them flush. */
const settle = () => Promise.resolve();

describe('holdWhileParked', () => {
  it('holds while parked without running the source, then catches up once on show', () => {
    const [live, setLive] = createSignal(true);
    const [text, setText] = createSignal('a');
    let sourceRuns = 0;
    const held = inRoot(() => {
      // A stand-in for an expensive parse of the streamed text.
      const parsed = () => {
        sourceRuns += 1;
        return text().toUpperCase();
      };
      const value = holdWhileParked(parsed, live);
      return createMemo(value);
    });
    expect(held()).toBe('A');
    const runsBeforePark = sourceRuns;

    setLive(false);
    setText('ab');
    setText('abc');
    expect(held()).toBe('A');
    expect(sourceRuns).toBe(runsBeforePark);

    setLive(true);
    expect(held()).toBe('ABC');
    expect(sourceRuns).toBe(runsBeforePark + 1);
  });

  it('reads the source when it first mounts parked', () => {
    const held = inRoot(() =>
      holdWhileParked(
        () => 'first',
        () => false
      )
    );
    expect(held()).toBe('first');
  });
});

describe('createLiveInterval', () => {
  it('stops ticking while parked and runs once on show', async () => {
    vi.useFakeTimers();
    const [live, setLive] = createSignal(true);
    let ticks = 0;
    inRoot(() => createLiveInterval(() => (ticks += 1), 1000, live));
    await settle();

    vi.advanceTimersByTime(3000);
    expect(ticks).toBe(3);

    setLive(false);
    vi.advanceTimersByTime(10_000);
    expect(ticks).toBe(3);

    setLive(true);
    expect(ticks).toBe(4);
    vi.advanceTimersByTime(1000);
    expect(ticks).toBe(5);
  });
});

describe('whileLive', () => {
  it('disposes what it set up on park and sets it up again on show', async () => {
    const [live, setLive] = createSignal(true);
    const events: string[] = [];
    inRoot(() =>
      whileLive(() => {
        events.push('setup');
        onCleanup(() => events.push('dispose'));
      }, live)
    );
    await settle();
    expect(events).toEqual(['setup']);

    setLive(false);
    expect(events).toEqual(['setup', 'dispose']);

    setLive(true);
    expect(events).toEqual(['setup', 'dispose', 'setup']);
  });
});

describe('shownAfterPaint', () => {
  it('turns off at once, and on only after the showing frame and the next have painted', async () => {
    vi.useFakeTimers({
      toFake: [
        'requestAnimationFrame',
        'cancelAnimationFrame',
        'setTimeout',
        'clearTimeout',
      ],
    });
    const [shown, setShown] = createSignal(true);
    const live = inRoot(() => shownAfterPaint(shown));
    await settle();
    expect(live()).toBe(true);

    setShown(false);
    expect(live()).toBe(false);

    setShown(true);
    // The switch paints with the pane still held.
    expect(live()).toBe(false);
    vi.advanceTimersToNextTimer(); // the frame
    expect(live()).toBe(false);
    vi.advanceTimersToNextTimer(); // the frame after it
    expect(live()).toBe(false);
    vi.advanceTimersToNextTimer(); // the task after it paints
    expect(live()).toBe(true);
  });

  it('parking again before the frame paints keeps the pane held', async () => {
    vi.useFakeTimers({
      toFake: [
        'requestAnimationFrame',
        'cancelAnimationFrame',
        'setTimeout',
        'clearTimeout',
      ],
    });
    const [shown, setShown] = createSignal(false);
    const live = inRoot(() => shownAfterPaint(shown));
    await settle();
    setShown(true);
    setShown(false);
    vi.runAllTimers();
    expect(live()).toBe(false);
  });
});
