import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { CommandMenuItem } from '../useCommandItems';
import { CommandResults } from './command-results';
import { SEARCHING_LINE_FADE_MS } from './searching-line';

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

/** The Web Animations API on the fake clock: plays forward, reverses from
 * where it is, and reports finishing as the browser does. */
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
    return this.position + this.playbackRate * (Date.now() - this.since);
  }
  reverse() {
    this.position = this.currentTime;
    this.since = Date.now();
    this.playbackRate = -this.playbackRate;
    this.schedule();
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
  const [searching, setSearching] = createSignal(true);
  render(() => (
    <CommandResults
      items={[{ type: 'command', id: 'row' } as unknown as CommandMenuItem]}
      selectedIndex={0}
      onSelect={() => {}}
      onItemMouseMove={() => {}}
      scrollSelectedIntoView={false}
      searching={searching()}
    />
  ));
  const list = screen.getByRole('listbox');
  const rowsHeight = list.style.height;

  await vi.advanceTimersByTimeAsync(301);
  expect(screen.getByText('Searching…')).toBeTruthy();
  expect(list.style.height).not.toBe(rowsHeight);

  // The answer lands 40 ms into the line's fade in: the line fades back out
  // over those 40 ms, keeping its space until it is gone.
  await vi.advanceTimersByTimeAsync(40);
  setSearching(false);
  await vi.advanceTimersByTimeAsync(20);
  expect(screen.getByText('Searching…')).toBeTruthy();
  expect(list.style.height).not.toBe(rowsHeight);
  await vi.advanceTimersByTimeAsync(SEARCHING_LINE_FADE_MS - 20);
  expect(screen.queryByText('Searching…')).toBeNull();
  expect(list.style.height).toBe(rowsHeight);
});
