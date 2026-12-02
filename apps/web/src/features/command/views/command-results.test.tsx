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

/** How long a new fake animation waits for its first frame, held at its start
 * until then, as on a busy thread. */
let firstFrameAfter = 0;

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
    if (firstFrameAfter === 0) {
      this.schedule();
      return;
    }
    // A new rate set before the first frame applies from it.
    this.pending = setTimeout(
      () => this.play(this.position, this.playbackRate),
      firstFrameAfter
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

it('fades the line back when the answer lands before its fade has started, however late its first frame', async () => {
  firstFrameAfter = 200;
  const results = renderResults();
  await vi.advanceTimersByTimeAsync(301);
  expect(lineShown()).toBe(true);

  // A busy thread holds the fade's first frame past the fade's length; the
  // answer lands before it. Held, the line would fade in only after that.
  await vi.advanceTimersByTimeAsync(170);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(31);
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
