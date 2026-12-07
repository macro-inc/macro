import { cleanup, render, screen } from '@solidjs/testing-library';
import { batch, createSignal, For, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { CommandMenuItem } from '../useCommandItems';
import { CommandResults } from './command-results';

vi.mock('@solid-primitives/resize-observer', () => ({
  createResizeObserver: () => {},
}));
vi.mock('@ui', () => ({
  CommandMenuEmptyState: (props: { children: JSX.Element }) => (
    <div>{props.children}</div>
  ),
}));
vi.mock('virtua/solid', () => ({
  VList: (props: {
    data: CommandMenuItem[];
    children: (item: CommandMenuItem, index: () => number) => JSX.Element;
  }) => (
    <div>
      <For each={props.data}>{props.children}</For>
    </div>
  ),
}));
vi.mock('../CommandItem', () => ({
  CommandItem: () => <div role="option" aria-selected="false" />,
}));

/** How long after a fade starts its first frame lays the line out, as on a
 * busy thread. */
let firstFrameAfter = 0;
/** How long after a fade starts the main thread sees it start, held at its
 * start until then. Chromium plays it on the compositor from its first frame,
 * and a busy main thread learns that late. */
let startSeenAfter = 0;

/** The Web Animations API on the fake clock, with Chromium's two quirks the
 * line works around: a finished animation does not resume on a new rate, and
 * `reverse()` on one that has not advanced yet jumps to its far end. */
class FakeAnimation {
  playState: AnimationPlayState = 'running';
  playbackRate = 1;
  onfinish: (() => void) | null = null;
  private position = 0;
  private since = Date.now();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private pending: ReturnType<typeof setTimeout> | undefined;
  constructor(private readonly duration: number) {
    if (startSeenAfter === 0) {
      this.schedule();
      return;
    }
    // A new rate set before then applies from then.
    this.pending = setTimeout(
      () => this.play(this.position, this.playbackRate),
      startSeenAfter
    );
  }
  get currentTime() {
    if (this.pending || this.playState !== 'running') return this.position;
    const at = this.position + this.playbackRate * (Date.now() - this.since);
    return Math.min(this.duration, Math.max(0, at));
  }
  updatePlaybackRate(rate: number) {
    if (this.playState === 'finished' || this.pending) {
      this.playbackRate = rate;
      return;
    }
    this.play(this.currentTime, rate);
  }
  reverse() {
    const rewinds =
      this.playbackRate > 0 &&
      (this.playState === 'finished' || this.currentTime <= 0);
    this.play(rewinds ? this.duration : this.currentTime, -this.playbackRate);
  }
  cancel() {
    clearTimeout(this.timer);
    clearTimeout(this.pending);
    this.pending = undefined;
    this.playState = 'idle';
  }
  private play(position: number, rate: number) {
    clearTimeout(this.pending);
    this.pending = undefined;
    this.position = position;
    this.since = Date.now();
    this.playbackRate = rate;
    this.playState = 'running';
    this.schedule();
  }
  private schedule() {
    clearTimeout(this.timer);
    const forward = this.playbackRate > 0;
    const left = forward ? this.duration - this.position : this.position;
    this.timer = setTimeout(() => {
      this.position = forward ? this.duration : 0;
      this.playState = 'finished';
      this.onfinish?.();
    }, left);
  }
}

/** Reports an observed element's size on the fade's first frame. */
class FakeResizeObserver {
  private timer: ReturnType<typeof setTimeout> | undefined;
  constructor(private readonly callback: ResizeObserverCallback) {}
  observe() {
    this.timer = setTimeout(
      () => this.callback([], this as unknown as ResizeObserver),
      firstFrameAfter
    );
  }
  unobserve() {}
  disconnect() {
    clearTimeout(this.timer);
  }
}

const ROW = { type: 'command', id: 'row' } as unknown as CommandMenuItem;
const LINE = 'Searching…';

function renderResults(rows: CommandMenuItem[] = [ROW]) {
  const [items, setItems] = createSignal(rows);
  const [searching, setSearching] = createSignal(true);
  render(() => (
    <CommandResults
      items={items()}
      selectedIndex={0}
      onSelect={() => {}}
      onItemMouseMove={() => {}}
      scrollSelectedIntoView={false}
      searching={searching()}
    />
  ));
  const list = screen.getByRole('listbox');
  return { list, setItems, setSearching };
}

const lineShown = () => screen.queryByText(LINE) !== null;

beforeEach(() => {
  vi.useFakeTimers();
  firstFrameAfter = 0;
  startSeenAfter = 0;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  Element.prototype.animate = function (
    _keyframes: Keyframe[] | PropertyIndexedKeyframes | null,
    options?: number | KeyframeAnimationOptions
  ) {
    const duration = typeof options === 'number' ? options : options?.duration;
    return new FakeAnimation(Number(duration)) as unknown as Animation;
  };
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  Reflect.deleteProperty(document, 'hidden');
  Reflect.deleteProperty(Element.prototype, 'animate');
  vi.useRealTimers();
});

it('fades the searching line back out at once when the answer lands while it is still fading in', async () => {
  const results = renderResults();
  const rowsHeight = results.list.style.height;

  await vi.advanceTimersByTimeAsync(301);
  expect(lineShown()).toBe(true);
  expect(results.list.style.height).not.toBe(rowsHeight);

  // The answer lands 40 ms into the line's fade in: the line fades back out
  // over those 40 ms, keeping its space until it is gone.
  await vi.advanceTimersByTimeAsync(40);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(20);
  expect(lineShown()).toBe(true);
  expect(results.list.style.height).not.toBe(rowsHeight);
  await vi.advanceTimersByTimeAsync(21);
  expect(lineShown()).toBe(false);
  expect(results.list.style.height).toBe(rowsHeight);
});

it('keeps a line that has faded in for the hold, then removes it at once', async () => {
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);

  // Answered just after the line had faded in: held until 500 ms after it
  // appeared, then gone at once rather than fading out.
  await vi.advanceTimersByTimeAsync(160);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(336);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(4);
  expect(lineShown()).toBe(false);
});

it('never starts the line once the search has answered, when the answer brings the rows', async () => {
  const results = renderResults([]);
  await vi.advanceTimersByTimeAsync(400);

  batch(() => {
    results.setItems([ROW]);
    results.setSearching(false);
  });
  for (let step = 0; step < 6; step++) {
    expect(lineShown()).toBe(false);
    await vi.advanceTimersByTimeAsync(100);
  }
});

it('shows the line again when rows that went away come back while the search runs', async () => {
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(341);
  expect(lineShown()).toBe(true);

  results.setItems([]);
  expect(lineShown()).toBe(false);
  results.setItems([ROW]);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(lineShown()).toBe(true);
});

it('keeps the full hold without the Web Animations API, as it cannot fade', async () => {
  Reflect.deleteProperty(Element.prototype, 'animate');
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);

  await vi.advanceTimersByTimeAsync(40);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(456);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(4);
  expect(lineShown()).toBe(false);
});

it('fades the line back when the answer lands just after rows listed late brought it in', async () => {
  const results = renderResults([]);
  await vi.advanceTimersByTimeAsync(500);
  expect(lineShown()).toBe(false);

  // The flag has been on for 200 ms, but the line only appears with the rows.
  results.setItems([ROW]);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(20);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(10);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(11);
  expect(lineShown()).toBe(false);
});

it('removes the line when the answer lands before its first frame, however late that frame', async () => {
  firstFrameAfter = 200;
  startSeenAfter = 200;
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);
  expect(lineShown()).toBe(true);

  // A busy thread holds the fade's first frame past the fade's length; the
  // answer lands before it. Held, the line would fade in only after that.
  await vi.advanceTimersByTimeAsync(170);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(1);
  expect(lineShown()).toBe(false);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(lineShown()).toBe(false);
});

it('waits out the delay again for the next search after the line faded back', async () => {
  firstFrameAfter = 200;
  startSeenAfter = 200;
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);
  await vi.advanceTimersByTimeAsync(170);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(80);

  // The next keystroke's search, while a held line would still be up.
  results.setSearching(true);
  for (let step = 0; step < 6; step++) {
    expect(lineShown()).toBe(false);
    await vi.advanceTimersByTimeAsync(49);
  }
  await vi.advanceTimersByTimeAsync(10);
  expect(lineShown()).toBe(true);
});

it('waits out the delay again for the next search after a painted line faded back', async () => {
  firstFrameAfter = 16;
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(341);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(80);

  results.setSearching(true);
  for (let step = 0; step < 6; step++) {
    expect(lineShown()).toBe(false);
    await vi.advanceTimersByTimeAsync(49);
  }
  await vi.advanceTimersByTimeAsync(10);
  expect(lineShown()).toBe(true);
});

it('holds a line whose fade ran on screen, though the busy thread has not yet seen it start', async () => {
  firstFrameAfter = 16;
  startSeenAfter = 400;
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);

  // The fade has played from its first frame by the time the answer lands,
  // while the main thread still reports it not started.
  await vi.advanceTimersByTimeAsync(200);
  results.setSearching(false);
  // Past when the main thread sees the fade start, inside the hold.
  await vi.advanceTimersByTimeAsync(250);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(60);
  expect(lineShown()).toBe(false);
});

it('waits out the delay again for the next search after an answer in a hidden tab', async () => {
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(461);
  // New rows first, so the line's effect runs before the flag's on the answer.
  results.setItems([ROW]);

  Object.defineProperty(document, 'hidden', {
    configurable: true,
    value: true,
  });
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(50);
  Reflect.deleteProperty(document, 'hidden');

  results.setSearching(true);
  await vi.advanceTimersByTimeAsync(1);
  expect(lineShown()).toBe(false);
  await vi.advanceTimersByTimeAsync(300);
  expect(lineShown()).toBe(true);
});

it('removes the line at once when the answer lands in a hidden tab', async () => {
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(341);

  // Turned around, its fade would wait on frames a hidden tab may never run,
  // and could still be there on return.
  Object.defineProperty(document, 'hidden', {
    configurable: true,
    value: true,
  });
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(1);
  expect(lineShown()).toBe(false);
});

/** Turns the line's fade back 100 ms in, then forward again 60 ms later by a
 * search that starts before the flag's drop, as when a busy thread takes the
 * next keystroke first: the fade plays forward again from 40 ms. */
async function replayFade(results: ReturnType<typeof renderResults>) {
  await vi.advanceTimersByTimeAsync(400);
  results.setSearching(false);
  vi.setSystemTime(Date.now() + 60);
  results.setSearching(true);
}

it('fades a replayed fade back from where it is when the answer lands before it has faded in again', async () => {
  const results = renderResults();
  await replayFade(results);

  // 100 ms into its fade, though 220 ms after its first frame.
  await vi.advanceTimersByTimeAsync(60);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(95);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(6);
  expect(lineShown()).toBe(false);
});

it('holds a replayed fade once it has faded in again', async () => {
  const results = renderResults();
  await replayFade(results);

  // Its fade ended 110 ms after it turned forward; held until 500 ms after
  // the line first appeared.
  await vi.advanceTimersByTimeAsync(120);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(160);
  expect(lineShown()).toBe(true);
  await vi.advanceTimersByTimeAsync(61);
  expect(lineShown()).toBe(false);
});

it('removes a line fading back out at once when a search changes in a hidden tab', async () => {
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(400);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(10);

  Object.defineProperty(document, 'hidden', {
    configurable: true,
    value: true,
  });
  results.setSearching(true);
  await vi.advanceTimersByTimeAsync(1);
  expect(lineShown()).toBe(false);
});

it('never shows a line whose search answers the moment it appears', async () => {
  const results = renderResults();
  while (!lineShown()) await vi.advanceTimersByTimeAsync(1);

  // Its fade has not advanced: turned around, it ends at once; reversed, it
  // would jump to fully shown and play back.
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(1);
  expect(lineShown()).toBe(false);
});
