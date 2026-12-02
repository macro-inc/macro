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

/** The Web Animations API on the fake clock: plays at its rate from where it
 * is, and reports finishing as the browser does. */
class FakeAnimation {
  playState: AnimationPlayState = 'running';
  playbackRate = 1;
  onfinish: (() => void) | null = null;
  private position = 0;
  private since = Date.now();
  private timer: ReturnType<typeof setTimeout> | undefined;
  constructor(private readonly duration: number) {
    this.schedule();
  }
  get currentTime() {
    const at = this.position + this.playbackRate * (Date.now() - this.since);
    return Math.min(this.duration, Math.max(0, at));
  }
  updatePlaybackRate(rate: number) {
    this.position = this.currentTime;
    this.since = Date.now();
    this.playbackRate = rate;
    this.playState = 'running';
    this.schedule();
  }
  reverse() {
    if (this.playState === 'finished') this.position = this.duration;
    this.updatePlaybackRate(-this.playbackRate);
  }
  cancel() {
    clearTimeout(this.timer);
    this.playState = 'idle';
  }
  private schedule() {
    clearTimeout(this.timer);
    const left =
      this.playbackRate > 0 ? this.duration - this.position : this.position;
    this.timer = setTimeout(() => {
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

  // Answered once the line had faded in: held until 500 ms after it
  // appeared, then gone at once rather than fading out.
  await vi.advanceTimersByTimeAsync(250);
  results.setSearching(false);
  await vi.advanceTimersByTimeAsync(246);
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
